import {
  fittedTextNodeHeight,
  type LayoutCore,
  type MeasureText,
} from '@kamiazya/whiteboard-canvas-render'
import {
  applyNodePatch,
  boundsOf,
  CANVAS_MAX_NODES,
  type CanvasEdge,
  type CanvasLine,
  endIn,
  frameHolds,
  isFrame,
  nodePatchField,
  type nodePatchFieldsSchema,
  nodeText,
  type SpatialCanvas,
  type SpatialNode,
  spatialNodeSchema,
} from '@kamiazya/whiteboard-model'
import type { z } from 'zod'
import { MCP_SCENE_APPEARANCE } from '../render/compose-canvas-scene.js'
import { describeIssues, fail } from './canvas-edit-error.js'
import type { geometryEntrySchema, Target } from './canvas-edit-ops.js'
import {
  overlaps,
  PLACEMENT_GUTTER_PX,
  PLACEMENT_WORK_PER_BATCH,
  PlacementCursor,
  PlacementMeter,
  placeWithin,
  prevailingWidth,
  type Rect,
  unplaceableWithin,
} from './canvas-edit-placement.js'
import { publishedKind } from './published-node-kind.js'

/**
 * The height a node needs for its own text, never less than the default it
 * would otherwise get.
 *
 * GROW-ONLY on purpose. A one-word node measures about 32px, and shrinking
 * every short node to that would redraw how a whole diagram looks for a
 * defect that is only ever about content NOT FITTING. The default stays the
 * floor; this only lifts it.
 *
 * Position does not matter here: `naturalNodeContentSize` lays the content
 * out unbounded, so only the width it wraps against is an input. That is what
 * breaks the circularity — placement needs a height, and the height needs a
 * width, not a position.
 */
export function fittedHeight(
  node: SpatialNode,
  measure: MeasureText,
  fallback: number,
  core: LayoutCore,
): number {
  // canvas-render's one fitted height, the same the editor grows a node to,
  // answered by the Rust core the daemon hands it.
  return Math.max(
    fallback,
    fittedTextNodeHeight(node, { measure, appearance: MCP_SCENE_APPEARANCE, core }),
  )
}

/**
 * Refuses a text node whose named height cannot hold its text at its width,
 * naming the height it needs. A named height is not kept however small
 * — "no height" and "a small height" are different inputs — because a model
 * names its neighbours' size to match them and the sentence is cut where
 * nothing it can see says so. Growing
 * the box silently would put it into whatever sits below, so the number
 * goes back to the caller instead.
 */
export function assertTextFits(
  index: number,
  opName: string,
  node: SpatialNode,
  measure: MeasureText,
  core: LayoutCore,
) {
  if (nodeText(node) === undefined) return
  // Whole pixels, as JSON Canvas sizes are; a box short by a fraction of one
  // is a box the renderer draws without a fade.
  const needs = Math.floor(fittedHeight(node, measure, 0, core))
  if (node.height < needs) {
    fail(
      index,
      opName,
      `its text needs ${needs}px of height at width ${node.width}; name at least that, or omit height and the box is sized to fit`,
    )
  }
}

/** The first `<prefix><n>` nobody on the canvas has taken. */
export function mintId(taken: ReadonlySet<string>, prefix: string): string {
  for (let i = 1; ; i++) {
    const candidate = `${prefix}${i}`
    if (!taken.has(candidate)) return candidate
  }
}

/**
 * A by-id lookup over an element array, rebuilt only when the array was
 * REPLACED: the session reassigns its arrays on every write and never splices
 * them, so identity says whether the index is current. A batch resolves ids
 * many times between writes — a tidy scope or a region list can name every
 * node on the board — and a linear `find` per id made that quadratic. The
 * first element under an id wins, which is what `find` answered.
 */
function lookupById<T extends { readonly id: string }>(): (
  list: readonly T[],
  id: string,
) => T | undefined {
  let indexed: readonly T[] | undefined
  let byId = new Map<string, T>()
  return (list, id) => {
    if (list !== indexed) {
      byId = new Map()
      for (const item of list) if (!byId.has(item.id)) byId.set(item.id, item)
      indexed = list
    }
    return byId.get(id)
  }
}

/**
 * The in-memory canvas one `wb_canvas_edit` batch edits, and the helpers that
 * keep its invariants.
 *
 * It exists so an operation can be a FUNCTION rather than a case in a switch.
 * Every op runs against these values and nothing reaches the doc until the
 * last one has applied — that is what makes the batch all-or-nothing — so an
 * op handler needs the whole set, and a 500-line closure was the only way to
 * give it to them while the state lived in `let` bindings. Holding it on one
 * object is what let the handlers move out; the arrays stay mutable and are
 * REASSIGNED rather than spliced, exactly as before, because the ops read
 * them as snapshots within a single op.
 *
 * The helpers are arrow properties rather than methods on purpose: several
 * are passed straight to `filter`/`map` (`enclosedBy(group)` is), and a
 * method reference would arrive unbound.
 */
export class CanvasEditSession {
  nodes: SpatialNode[]
  edges: CanvasEdge[]
  lines: CanvasLine[]
  /**
   * Read ONCE, off the board as it stood before this batch — the same
   * anchoring `PlacementCursor` does, and for the same reason: re-reading
   * it per node would have each addition chase the ones this batch is
   * adding, so on an empty board the second box would inherit the first's
   * fallback as though the board had always used it.
   */
  readonly boardWidth: number | undefined
  readonly nodeLocks: Set<string>
  readonly edgeLocks: Set<string>
  readonly touchedNodes = new Set<string>()
  readonly touchedEdges = new Set<string>()
  readonly touchedLines = new Set<string>()
  readonly geometry = new Map<string, z.infer<typeof geometryEntrySchema>>()
  readonly cursor = new PlacementCursor()
  /**
   * Whether this batch has tidied. A tidy lays out the whole board, so a
   * batch takes one: a second is refused rather than run, since a batch of
   * them costs the write lock a whole-board layout per op.
   */
  tidied = false
  /**
   * How many nodes this batch has placed inside groups. Each placement is
   * a packing search over the group, and nothing else bounds the sum: a
   * batch alternating `region.set` between two groups moves the same
   * members on every op. One canvas's worth is what a batch may place.
   */
  placedInside = 0
  /**
   * What this batch's placements inside groups may cost between them. The
   * count of nodes above does not bound it: one node can cost a walk past
   * every member of the group in every row, and each op walks again.
   */
  private readonly placementMeter = new PlacementMeter(PLACEMENT_WORK_PER_BATCH)
  /**
   * How many nodes this batch's `node.patch` ops have targeted between them.
   * A selector expands to every node it reaches, and a patch that changes
   * text measures each one, so 200 selector-wide ops would measure the
   * board 200 times. One canvas's worth is what a batch may patch.
   */
  patchedNodes = 0
  /**
   * Groups this batch put at the cursor, with the sizes they were given
   * (a default is not a choice). A caller that adds a group with no
   * position and then declares its members has said where the group
   * goes: around them. Placing it at the cursor and pulling the members
   * in put a row the caller had just drawn into a column inside a
   * default box, and every model then spent two calls undoing it.
   */
  readonly placedByCursor = new Map<string, { width?: number; height?: number; placed?: true }>()
  /**
   * Undefined unless some op creates a text node or changes what decides
   * whether one's text fits — the composition root's measurer parses a font
   * on first use, and a batch of moves and locks should not pay for that.
   */
  readonly measure: MeasureText | undefined
  /** The Rust core the measurer's sizing is answered by. */
  readonly core: LayoutCore | undefined

  constructor(
    canvas: SpatialCanvas,
    locks: { readonly nodes: Iterable<string>; readonly edges: Iterable<string> },
    measure: MeasureText | undefined,
    core?: LayoutCore,
  ) {
    this.nodes = [...canvas.nodes]
    this.boardWidth = prevailingWidth(canvas.nodes)
    this.edges = [...canvas.edges]
    this.lines = [...(canvas.lines ?? [])]
    this.nodeLocks = new Set(locks.nodes)
    this.edgeLocks = new Set(locks.edges)
    this.measure = measure
    this.core = core
  }

  private readonly nodeById = lookupById<SpatialNode>()
  private readonly edgeById = lookupById<CanvasEdge>()
  nodeAt = (id: string) => this.nodeById(this.nodes, id)
  edgeAt = (id: string) => this.edgeById(this.edges, id)
  lineAt = (id: string) => this.lines.find((line) => line.id === id)

  groupNamed = (index: number, opName: string, id: string): SpatialNode => {
    const group = this.nodeAt(id)
    if (group === undefined || !isFrame(group)) {
      fail(
        index,
        opName,
        `"${id}" is not a group on the canvas; within names one to place inside — to wrap boxes that already exist in a new group, add the group and then region.set`,
      )
    }
    return group
  }
  /** Strict containment in a group's CURRENT box, the group itself excluded. */
  enclosedBy =
    (group: SpatialNode) =>
    (node: SpatialNode): boolean =>
      node.id !== group.id && frameHolds(group, node)
  /**
   * Grows a group so that every rect is inside it, gutter included.
   * Grow-only, only when a rect reaches past the right or bottom edge
   * less `keep` (a caller's own position is honoured to the edge; a
   * position this batch chose keeps the gutter, since flush with the
   * frame reads as jammed), and the top-left stays put, so re-applying
   * the same op stays a no-op; what it can do is enclose a neighbour
   * that sat just past the old edge, which the next region.set will
   * then see in scope — geometry is geometry, and the result reports
   * the size. A rect before the top-left is the caller's to move;
   * callers refuse it.
   */
  growToHold = (
    index: number,
    opName: string,
    group: SpatialNode,
    rects: readonly Rect[],
    keep = 0,
  ): void => {
    const bounds = this.nodeAt(group.id) ?? group
    const needed = rects.reduce(
      (acc, rect) => {
        const right = rect.x + rect.width
        const bottom = rect.y + rect.height
        return {
          width:
            right + keep > bounds.x + bounds.width
              ? Math.max(acc.width, right + PLACEMENT_GUTTER_PX - bounds.x)
              : acc.width,
          height:
            bottom + keep > bounds.y + bounds.height
              ? Math.max(acc.height, bottom + PLACEMENT_GUTTER_PX - bounds.y)
              : acc.height,
        }
      },
      { width: bounds.width, height: bounds.height },
    )
    if (needed.width <= bounds.width && needed.height <= bounds.height) return
    // Never over a neighbour. Growth that swallows a node just past the
    // old edge makes it a member the next region.set deletes by
    // omission — so a node the old box did not overlap is a wall, and
    // the refusal names it.
    const grownBox = { ...bounds, width: needed.width, height: needed.height }
    const wall = this.nodes.find(
      (node) => node.id !== bounds.id && !overlaps(node, bounds) && overlaps(node, grownBox),
    )
    if (wall !== undefined) {
      fail(
        index,
        opName,
        `"${bounds.id}" would have to grow to ${needed.width}x${needed.height} and that reaches "${wall.id}"; move "${wall.id}" or place the node elsewhere`,
      )
    }
    if (this.nodeLocks.has(bounds.id)) {
      fail(
        index,
        opName,
        `"${bounds.id}" is locked and too small for what goes in it (needs ${needed.width}x${needed.height}); unlock it, or keep each node inside it`,
      )
    }
    const grown: SpatialNode = { ...bounds, width: needed.width, height: needed.height }
    this.nodes = this.nodes.map((node) => (node.id === grown.id ? grown : node))
    this.touchedNodes.add(grown.id)
    this.geometry.set(grown.id, {
      id: grown.id,
      x: grown.x,
      y: grown.y,
      width: grown.width,
      height: grown.height,
    })
  }
  /**
   * Places sizes inside a group around what it already holds. A
   * placement is this batch's own arithmetic, so a placement that lands
   * outside is its to fix, not the caller's: the group grows.
   */
  placeInside = (
    index: number,
    opName: string,
    group: SpatialNode,
    sizes: readonly { width: number; height: number }[],
  ): { x: number; y: number }[] => {
    const placing = this.placedInside + sizes.length
    if (placing > CANVAS_MAX_NODES) {
      fail(
        index,
        opName,
        `a batch places at most ${CANVAS_MAX_NODES} nodes inside groups, and this op would take it to ${placing}; move the rest in another call`,
      )
    }
    this.placedInside = placing
    const bounds = this.nodeAt(group.id) ?? group
    const unplaceable = unplaceableWithin(bounds, sizes)
    if (unplaceable !== undefined) fail(index, opName, unplaceable)
    const placements = placeWithin(
      bounds,
      sizes,
      this.nodes.filter(this.enclosedBy(bounds)),
      this.placementMeter,
    )
    if (placements === undefined) {
      fail(
        index,
        opName,
        `placing inside "${bounds.id}" took more work than a batch may spend finding room in groups; give the node explicit x/y, or place the rest in another call`,
      )
    }
    this.growToHold(
      index,
      opName,
      bounds,
      placements.map((at, i) => ({ ...at, ...(sizes[i] ?? { width: 0, height: 0 }) })),
      PLACEMENT_GUTTER_PX,
    )
    return placements
  }

  /**
   * Puts a group this batch placed at the cursor around what is put in
   * it: the rects' bounds plus the gutter, joined with the group's
   * current box when it already holds something, never smaller than a
   * size it was given. A bystander in that box would become a member
   * the next region.set deletes by omission, so it is a wall; a frame
   * the box nests inside is not.
   */
  placeAround = (
    index: number,
    opName: string,
    group: SpatialNode,
    rects: readonly SpatialNode[],
    given: { width?: number; height?: number; placed?: true },
  ): SpatialNode => {
    // The cursor's box holds nothing, whatever it happens to cover: only
    // a box already placed around members is joined with the next.
    const holding = given.placed === true
    const around = rects.map((r) => ({
      x: r.x - PLACEMENT_GUTTER_PX,
      y: r.y - PLACEMENT_GUTTER_PX,
      width: r.width + 2 * PLACEMENT_GUTTER_PX,
      height: r.height + 2 * PLACEMENT_GUTTER_PX,
    }))
    const covered = boundsOf(holding ? [...around, group] : around) ?? group
    // A locked box its members already fit inside is kept as it stands:
    // recomputing it from its edges can move a width by a rounding ulp.
    const keeps =
      holding && this.nodeLocks.has(group.id) && around.every((rect) => frameHolds(group, rect))
    const box = keeps
      ? { x: group.x, y: group.y, width: group.width, height: group.height }
      : {
          x: covered.x,
          y: covered.y,
          width: Math.max(given.width ?? 0, covered.width),
          height: Math.max(given.height ?? 0, covered.height),
        }
    this.refuseIfWalled(index, opName, group, new Set(rects.map((r) => r.id)), box, given)
    const placed = { ...group, ...box }
    // A locked group keeps its box, as it does when growth would reach it.
    const reshaped =
      box.x !== group.x ||
      box.y !== group.y ||
      box.width !== group.width ||
      box.height !== group.height
    if (reshaped && this.nodeLocks.has(group.id)) {
      fail(
        index,
        opName,
        `"${group.id}" is locked and placing it around its members would reshape it to ${box.width}x${box.height}; unlock it, or keep each node inside it`,
      )
    }
    this.nodes = this.nodes.map((node) => (node.id === group.id ? placed : node))
    this.touchedNodes.add(group.id)
    this.geometry.set(group.id, { id: group.id, ...box })
    this.placedByCursor.set(group.id, { ...given, placed: true })
    return placed
  }

  private refuseIfWalled(
    index: number,
    opName: string,
    group: SpatialNode,
    members: ReadonlySet<string>,
    box: Rect,
    given: { placed?: true },
  ): void {
    // What a placed group already encloses is its own to hold; the box of
    // one still at the cursor covers whatever happened to be there, so a
    // node in it is a bystander like any other.
    //
    // Another group this batch put at the cursor, still holding
    // nothing, is not a wall: it follows its own members when they
    // come, and until then the cursor's spot is nobody's choice.
    const unsettled = (node: SpatialNode) =>
      this.placedByCursor.has(node.id) && this.placedByCursor.get(node.id)?.placed !== true
    const wall = this.nodes.find(
      (node) =>
        node.id !== group.id &&
        !members.has(node.id) &&
        !(given.placed === true && this.enclosedBy(group)(node)) &&
        !unsettled(node) &&
        overlaps(node, box) &&
        !(isFrame(node) && this.enclosedBy(node)({ ...group, ...box })),
    )
    if (wall !== undefined) {
      fail(
        index,
        opName,
        `"${group.id}" placed around its members would reach "${wall.id}"; move "${wall.id}", or give "${group.id}" a position and size`,
      )
    }
  }

  /** The node ids one target selects, in canvas order; never empty. */
  nodeTargets = (index: number, opName: string, target: Target): string[] => {
    if (target.id !== undefined) {
      if (this.nodeAt(target.id) === undefined) {
        fail(index, opName, `node "${target.id}" is not on the canvas`)
      }
      return [target.id]
    }
    if (target.within !== undefined) {
      const group = this.groupNamed(index, opName, target.within)
      const ids = this.nodes.filter(this.enclosedBy(group)).map((node) => node.id)
      if (ids.length === 0) fail(index, opName, `no node is inside "${group.id}"`)
      return ids
    }
    if (this.nodes.length === 0) fail(index, opName, 'the canvas has no nodes')
    return this.nodes.map((node) => node.id)
  }
  edgeTargets = (index: number, opName: string, target: Target): string[] => {
    if (target.id !== undefined) {
      if (this.edgeAt(target.id) === undefined) {
        fail(index, opName, `edge "${target.id}" is not on the canvas`)
      }
      return [target.id]
    }
    if (target.within !== undefined) {
      const group = this.groupNamed(index, opName, target.within)
      const inside = new Set(this.nodes.filter(this.enclosedBy(group)).map((node) => node.id))
      const ids = this.edges
        .filter((edge) => endIn(edge.from, inside) && endIn(edge.to, inside))
        .map((edge) => edge.id)
      if (ids.length === 0) fail(index, opName, `no edge has both ends inside "${group.id}"`)
      return ids
    }
    if (this.edges.length === 0) fail(index, opName, 'the canvas has no edges')
    return this.edges.map((edge) => edge.id)
  }

  issues = (error: z.ZodError): string => describeIssues(error)
  /**
   * Applies one patch to every id an op selected, writing the board back in
   * ONE pass. Writing each node back by re-mapping the board also replaced
   * the array the by-id index is keyed on, so the next lookup rebuilt it:
   * a selector-wide patch was quadratic in the board, per op.
   */
  patchNodes = (
    index: number,
    opName: string,
    ids: readonly string[],
    patch: z.infer<typeof nodePatchFieldsSchema>,
  ): void => {
    const patching = this.patchedNodes + ids.length
    if (patching > CANVAS_MAX_NODES) {
      fail(
        index,
        opName,
        `a batch patches at most ${CANVAS_MAX_NODES} nodes between its node.patch ops, and this op would take it to ${patching}; put the fields in one op, or patch the rest in another call`,
      )
    }
    this.patchedNodes = patching
    const updated = new Map<string, SpatialNode>()
    for (const id of ids) {
      const node = updated.get(id) ?? this.nodeAt(id)
      if (node === undefined) fail(index, opName, `node "${id}" is not on the canvas`)
      updated.set(id, this.patchedNode(index, opName, node, patch))
    }
    this.nodes = this.nodes.map((existing) => updated.get(existing.id) ?? existing)
    for (const id of updated.keys()) this.touchedNodes.add(id)
  }

  private readonly patchedNode = (
    index: number,
    opName: string,
    node: SpatialNode,
    patch: z.infer<typeof nodePatchFieldsSchema>,
  ): SpatialNode => {
    // A content key the TARGET has no room for. `applyNodePatch` IGNORES
    // one — it answers what the patch means, and a proposal has nobody to
    // deliver a refusal to — so the tool asks what the patch actually
    // took. Read back through the same seam rather than against a second
    // table of which key goes with which kind: a key that did not land is
    // exactly a key the node has no room for.
    //
    // Before ADR-0038 decision 3 the node schemas' strictness detected
    // this, and the message below was already written by hand because
    // "Unrecognized key" names the key and NOT the kind. Dissolving the
    // union takes the detector away, so it moves here; the message it
    // feeds is unchanged, and so is what a caller sees.
    const applied = applyNodePatch(node, patch)
    const unheld = (Object.keys(patch) as (keyof typeof patch)[]).filter(
      (key) => patch[key] !== undefined && !Object.is(nodePatchField(applied, key), patch[key]),
    )
    if (unheld.length > 0) {
      fail(
        index,
        opName,
        `a ${publishedKind(node)} node has no ${unheld.join(', ')} — the patch would have been ` +
          'accepted and silently dropped, so it is refused instead',
      )
    }
    const parsed = spatialNodeSchema.safeParse(applied)
    // Every key the patch schema admits either lands or is refused as
    // unheld above, and a stored node was parsed strictly on read, so the
    // re-parse names no unknown key. What it can still refuse is the
    // combination: the node the patch produced, judged whole.
    if (!parsed.success) {
      fail(index, opName, this.issues(parsed.error))
    }
    const updated = parsed.data
    if (
      this.measure !== undefined &&
      this.core !== undefined &&
      (patch.text !== undefined || patch.width !== undefined || patch.height !== undefined)
    ) {
      assertTextFits(index, opName, updated, this.measure, this.core)
    }
    return updated
  }
}
