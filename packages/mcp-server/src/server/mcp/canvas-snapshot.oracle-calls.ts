/**
 * The calls `canvas-snapshot.oracle.test.ts` records, by what each one is
 * about: the boards the tool reads, the refusals it owns, the arguments the
 * SDK refuses, the boards laid out, and the calls the Rust core leaves
 * pending, last: a layout holding a fence, whose tokens the host's tokeniser
 * answers and no port carries, and facets whose key order only npm loro's
 * hash map knows.
 */

type Message = Record<string, unknown>

const W = '01ARZ3NDEKTSV4RRFFQ69G5FAV'
const SEGMENT = 'notes'
const NOTHING = '01BX5ZZKBKACTAV9WEVGEMMVRZ'

type Ids = Record<string, string>
type Asked = [string, Message | undefined]

/** The documents the record holds, created in one batch. */
export const documentsForTests: Message[] = [
  { op: 'document.create', path: 'note', kind: 'markdown', markdown: '---\ntype: note\n---\nb\n' },
  { op: 'document.create', path: 'board', kind: 'spatial' },
  { op: 'document.create', path: 'empty', kind: 'spatial' },
  { op: 'document.create', path: 'crowded', kind: 'spatial' },
  { op: 'document.create', path: 'elderly', kind: 'spatial' },
  { op: 'document.create', path: 'wide', kind: 'spatial' },
  { op: 'document.create', path: 'wide-ink', kind: 'spatial' },
  { op: 'document.create', path: 'turned', kind: 'spatial' },
  { op: 'document.create', path: 'measured', kind: 'spatial' },
  { op: 'document.create', path: 'fenced', kind: 'spatial' },
  {
    op: 'document.create',
    path: 'relabelled',
    kind: 'markdown',
    markdown: '---\ntype: note\n---\nr\n',
  },
]

/** Exactly as many UTF-16 units as the snapshot keeps of a text. */
const AT_THE_CUT = 'k'.repeat(400)

/**
 * Past the cut in UTF-16 units and short of it in code points: 150 astral
 * characters are 300 units, so the cut falls 100 units into the tail.
 */
const ASTRAL = `${'\u{1F600}'.repeat(150)}${'a'.repeat(150)}`

/** Every kind of node, dressed and not, and edges and lines in every shape. */
export const boardOpsForTests: Message[] = [
  {
    op: 'node.add',
    node: {
      id: 'pad',
      type: 'text',
      text: 'Launch pad',
      x: 0.1,
      y: -12.5,
      width: 240.25,
      height: 60,
      color: '1',
      facets: { 'other.note/v1': { z: [0.30000000000000004, true, null, -0] } },
    },
  },
  {
    op: 'node.add',
    node: { id: 'long', type: 'text', text: `${'word '.repeat(90)}end`, x: 300, y: 0 },
  },
  { op: 'node.add', node: { id: 'exact', type: 'text', text: AT_THE_CUT, x: 600, y: 0 } },
  { op: 'node.add', node: { id: 'astral', type: 'text', text: ASTRAL, x: 900, y: 0 } },
  { op: 'node.add', node: { id: 'blank', type: 'text', text: '', x: 1200, y: 0 } },
  {
    op: 'node.add',
    node: { id: 'zone', type: 'group', label: 'Zone', background: 'bg.png', x: -400, y: -400 },
  },
  { op: 'node.add', node: { id: 'bare', type: 'group', x: -800, y: 1e21, width: 1e-7 } },
  {
    op: 'node.add',
    node: {
      id: 'doc',
      type: 'file',
      file: 'notes/a.md',
      subpath: '#Top',
      x: 0,
      y: 300,
      color: '#ff0000',
    },
  },
  {
    op: 'node.add',
    node: { id: 'site', type: 'link', url: 'https://example.com/a?b=1', x: 300, y: 300 },
  },
  {
    op: 'edge.add',
    edge: {
      id: 'fuels',
      from: { node: 'pad', side: 'right', end: 'none' },
      to: { node: 'site', end: 'arrow' },
      label: 'fuels',
      color: '2',
      bends: [
        { x: 1.5, y: 2 },
        { x: -0, y: 7.000000000000001 },
      ],
      facets: { 'other.wire/v0': { b: { a: 1 } } },
    },
  },
  {
    op: 'edge.add',
    edge: { id: 'plain', from: { node: 'zone', side: 'top' }, to: { node: 'bare' } },
  },
  {
    op: 'line.add',
    line: {
      id: 'ink',
      from: { kind: 'point', point: { x: -1, y: 0.5 } },
      to: { kind: 'node', node: 'pad', side: 'left', end: 'arrow' },
      label: 'look',
      color: '#00ff00',
      bends: [{ x: 3, y: 4 }],
      facets: { 'other.ink/v0': { w: 1 } },
    },
  },
  {
    op: 'line.add',
    line: {
      id: 'stroke',
      from: { kind: 'point', point: { x: 0, y: 0 } },
      to: { kind: 'point', point: { x: 10, y: 10 } },
    },
  },
]

/** A text node of one unbreakable word in a box of one line's height, `width` wide, at `x`. */
const word = (id: string, text: string, width: number, x: number): Message => ({
  op: 'node.add',
  node: { id, type: 'text', text, x, y: 0, width, height: 65 },
})

/**
 * Words whose boxes fit them on one line in the vendored Roboto, each `width`
 * short of what another measurer makes of the word (the constant-ratio
 * estimate for the `i`s, the regular face for an italic, a bold or a bold
 * italic run, the bold face for an italic one, the italic face for a bold
 * italic one or a bold one: Roboto's slash is wider in Italic than in Bold),
 * so a layout measured in the wrong face wraps it and finds it
 * `overflows`.
 */
export const measuredOpsForTests: Message[] = [
  word('narrow', 'iiiiiiiiiiii', 100, 0),
  word('italic', '*WWWWWWWW*', 127, 200),
  word('bold', '**mmmmmmmm**', 127, 400),
  word('both', '***WWWWWWWW***', 125, 600),
  word('slashes', '**//////////////**', 102, 800),
  {
    op: 'node.add',
    node: {
      id: 'squeezed',
      type: 'text',
      text: 'word '.repeat(8).trim(),
      x: 1000,
      y: 0,
      width: 100,
    },
  },
]

/** A fence the default highlighter colours. */
export const fencedOpsForTests: Message[] = [
  {
    op: 'node.add',
    node: { id: 'code', type: 'text', text: '```js\nconst a = 1\n```', x: 0, y: 0 },
  },
]

/**
 * Facets whose keys reach the TypeScript in the order of npm loro's hash map:
 * a payload object of two keys on a node, and a bucket of two facets on a
 * line.
 */
export const wideOpsForTests: Record<string, Message[]> = {
  wide: [
    {
      op: 'node.add',
      node: {
        id: 'w',
        type: 'text',
        text: 'W',
        x: 0,
        y: 0,
        facets: { 'other.note/v1': { b: 1, a: 2 } },
      },
    },
  ],
  'wide-ink': [
    {
      op: 'line.add',
      line: {
        id: 'l',
        from: { kind: 'point', point: { x: 0, y: 0 } },
        to: { kind: 'point', point: { x: 1, y: 1 } },
        facets: { 'other.b/v0': 1, 'other.a/v0': 2 },
      },
    },
  ],
}

/** The tags the board's elements carry, written through `wb_facet_set`. */
export const boardTagsForTests: Message[] = [
  { nodeId: 'pad', tags: { add: ['health:ok', 'plain'] } },
  { edgeId: 'plain', tags: { add: ['wire'] } },
  { nodeId: 'zone', tags: { add: ['gone'] } },
  { nodeId: 'zone', tags: { remove: ['gone'] } },
]

export const boardLocksForTests: Message[] = [
  { op: 'node.lock', id: 'pad', locked: true },
  { op: 'node.lock', id: 'zone', locked: true },
  { op: 'edge.lock', id: 'fuels', locked: true },
]

/** One past each cap: 301 nodes, 601 edges and 601 lines, in batches the edit tool takes. */
export function crowdedBatchesForTests(): Message[][] {
  const ops: Message[] = []
  for (let at = 0; at <= 300; at += 1) {
    ops.push({
      op: 'node.add',
      node: { id: `n${at}`, type: 'text', text: `${at}`, x: at * 10, y: 0 },
    })
  }
  for (let at = 0; at <= 600; at += 1) {
    ops.push({
      op: 'edge.add',
      edge: { id: `e${at}`, from: { node: `n${at % 301}` }, to: { node: `n${(at + 1) % 301}` } },
    })
  }
  for (let at = 0; at <= 600; at += 1) {
    ops.push({
      op: 'line.add',
      line: {
        id: `l${at}`,
        from: { kind: 'point', point: { x: at, y: 0 } },
        to: { kind: 'point', point: { x: at, y: 1 } },
      },
    })
  }
  const batches: Message[][] = []
  for (let at = 0; at < ops.length; at += 200) batches.push(ops.slice(at, at + 200))
  return batches
}

/** Reads the tool answers. */
function reads(ids: Ids): Asked[] {
  const of = (path: string, more: Message = {}): Message => ({
    workspaceId: W,
    documentId: ids[path],
    ...more,
  })
  return [
    ['the board', of('board')],
    ['the board with its layout declined', of('board', { layout: false })],
    ['the board by the workspace segment', { ...of('board'), workspaceId: SEGMENT }],
    ['an empty board', of('empty')],
    ['a board past every cap', of('crowded')],
  ]
}

/** Refusals the tool owns, with and without a layout asked for. */
function refusals(ids: Ids): Asked[] {
  const of = (path: string, more: Message = {}): Message => ({
    workspaceId: W,
    documentId: ids[path],
    ...more,
  })
  return [
    ['a note', of('note')],
    ['a note asked for its layout', of('note', { layout: true })],
    ['a document the workspace does not hold', { workspaceId: W, documentId: NOTHING }],
    [
      'a document the workspace does not hold, its layout asked for',
      { workspaceId: W, documentId: NOTHING, layout: true },
    ],
    ['an unknown workspace', { workspaceId: 'nowhere', documentId: ids.board }],
    [
      'an unknown workspace, a layout asked for',
      { workspaceId: 'nowhere', documentId: ids.board, layout: true },
    ],
    ['a board in a retired shape', of('elderly')],
    ['a board in a retired shape, its layout asked for', of('elderly', { layout: true })],
    ['a board whose own kind says markdown', of('turned')],
    ['a note whose own kind says spatial', of('relabelled')],
  ]
}

/** Arguments the SDK refuses before the tool runs. */
function malformed(ids: Ids): Asked[] {
  return [
    ['no arguments', undefined],
    ['no document', { workspaceId: W }],
    ['a document id that is not a ULID', { workspaceId: W, documentId: 'board' }],
    ['a layout that is not a flag', { workspaceId: W, documentId: ids.board, layout: 'yes' }],
    ['an unknown key', { workspaceId: W, documentId: ids.board, extra: 1 }],
    ['a workspace address of three parts', { workspaceId: 'a/b/c', documentId: ids.board }],
    ['a workspace that is not text', { workspaceId: 7, documentId: ids.board }],
  ]
}

/** Boards laid out, their digest and the nodes too small for their content beside them. */
function layouts(ids: Ids): Asked[] {
  const of = (path: string): Message => ({ workspaceId: W, documentId: ids[path], layout: true })
  return [
    ['the board laid out', of('board')],
    ['an empty board laid out', of('empty')],
    ['a board past every cap laid out', of('crowded')],
    ['a board measured in each face laid out', of('measured')],
  ]
}

/**
 * What the Rust core leaves pending: a layout over a fence, whose tokens the
 * host's tokeniser answers, and facets whose order only npm loro's hash map
 * knows.
 */
function pending(ids: Ids): Asked[] {
  const of = (path: string, more: Message = {}): Message => ({
    workspaceId: W,
    documentId: ids[path],
    ...more,
  })
  return [
    ['a board holding a fence laid out', of('fenced', { layout: true })],
    ['a facet payload of two keys', of('wide')],
    ['a facet bucket of two facets on a line', of('wide-ink')],
  ]
}

export function calls(ids: Ids): Asked[] {
  return [...reads(ids), ...refusals(ids), ...malformed(ids), ...layouts(ids), ...pending(ids)]
}
