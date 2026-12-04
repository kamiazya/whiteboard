/**
 * The calls `canvas-edit.oracle.test.ts` records, by what each one is about.
 *
 * The record is CUMULATIVE: each call is answered over the records the calls
 * before it left. So the calls are in two runs. First, every call the Rust
 * ops layer answers: the refusals (which move nothing), then the edits, each
 * of which changes one root of one board, then the proposals, each of which
 * grows a board's proposals plane alone. Then, last, the calls it leaves
 * pending — a text node a measurer would size, a placement inside a group, a
 * stencil, a write that changes several roots of a document at once, facets
 * only npm loro's hash map orders — several of which the TypeScript answers
 * by writing; a call after them would read a record the Rust side never
 * wrote.
 */

type Message = Record<string, unknown>

const W = '01ARZ3NDEKTSV4RRFFQ69G5FAV'
const C = '01ARZ3NDEKTSV4RRFFQ69G5FAW'
const NOTHING = '01BX5ZZKBKACTAV9WEVGEMMVRZ'

type Ids = Record<string, string>
type Asked = [string, Message | undefined]

/** The board's documents, created in one batch. */
export const documentsForTests: Message[] = [
  { op: 'document.create', path: 'note', kind: 'markdown', markdown: '---\ntype: note\n---\nb\n' },
  { op: 'document.create', path: 'board', kind: 'spatial' },
  { op: 'document.create', path: 'plain', kind: 'spatial' },
  { op: 'document.create', path: 'empty', kind: 'spatial' },
  { op: 'document.create', path: 'wide', kind: 'spatial' },
  { op: 'document.create', path: 'dangling', kind: 'spatial' },
  { op: 'document.create', path: 'unkinded', kind: 'spatial' },
  { op: 'document.create', path: 'unclaimed', kind: 'spatial' },
]

/** The crowd's one board, which holds a canvas's worth of nodes and edges. */
export const crowdForTests: Message[] = [
  { op: 'document.create', path: 'crowded', kind: 'spatial' },
]

const box = (id: string, type: string, x: number, y: number, more: Message = {}): Message => ({
  op: 'node.add',
  node: { id, type, x, y, width: 200, height: 100, ...more },
})

/** Every kind of node, a group holding two, locks, edges and ink. */
export const boardOpsForTests: Message[] = [
  box('t1', 'text', 0, 0, { text: 'one\ntwo\nthree' }),
  box('t2', 'text', 300, 0, { text: 'solo' }),
  box('f1', 'file', 0, 200, { file: 'notes/a.md' }),
  {
    op: 'node.add',
    node: { id: 'g1', type: 'group', label: 'G', x: 600, y: 0, width: 400, height: 300 },
  },
  {
    op: 'node.add',
    node: { id: 'm1', type: 'file', file: 'm1.md', x: 620, y: 20, width: 100, height: 60 },
  },
  {
    op: 'node.add',
    node: { id: 'm2', type: 'file', file: 'm2.md', x: 760, y: 20, width: 100, height: 60 },
  },
  box('lk', 'link', 0, 400, { url: 'https://example.com/a' }),
  box('L', 'file', 300, 400, { file: 'locked.md' }),
  { op: 'node.add', node: { id: 'g2', type: 'group', x: 1200, y: 0, width: 200, height: 200 } },
  { op: 'edge.add', edge: { id: 'e1', from: { node: 't1' }, to: { node: 'f1' } } },
  { op: 'edge.add', edge: { id: 'e2', from: { node: 'm1' }, to: { node: 'm2', end: 'arrow' } } },
  { op: 'edge.add', edge: { id: 'eL', from: { node: 't2' }, to: { node: 'L' } } },
  { op: 'edge.add', edge: { id: 'e3', from: { node: 'f1', side: 'bottom' }, to: { node: 'lk' } } },
  { op: 'edge.add', edge: { id: 'e5', from: { node: 'm2' }, to: { node: 'f1' } } },
  {
    op: 'line.add',
    line: {
      id: 'l1',
      from: { kind: 'point', point: { x: -50, y: -50 } },
      to: { kind: 'point', point: { x: -10, y: -10 } },
    },
  },
  {
    op: 'line.add',
    line: {
      id: 'l2',
      from: { kind: 'node', node: 't1', side: 'left' },
      to: { kind: 'point', point: { x: -100, y: 50 } },
    },
  },
]

export const boardLocksForTests: Message[] = [
  { op: 'node.lock', id: 'L', locked: true },
  { op: 'edge.lock', id: 'eL', locked: true },
]

/** A second board the edits that empty a board are made on. */
export const plainOpsForTests: Message[] = [
  box('p1', 'file', 0, 0, { file: 'p1.md' }),
  box('p2', 'file', 300, 0, { file: 'p2.md', width: 150 }),
  box('p3', 'file', 0, 300, { file: 'p3.md', width: 150 }),
  { op: 'edge.add', edge: { id: 'pe1', from: { node: 'p1' }, to: { node: 'p2' } } },
  { op: 'edge.add', edge: { id: 'pe2', from: { node: 'p2' }, to: { node: 'p3' } } },
]

/** A node whose facet payload holds two keys, which npm loro's hash map orders. */
export const wideOpsForTests: Message[] = [
  box('w', 'file', 0, 0, { file: 'w.md', facets: { 'other.note/v1': { b: 1, a: 2 } } }),
]

/** One box of the crowd: tiny, and in a row nobody reads. */
const crowdBox = (at: number): Message => ({
  op: 'node.add',
  node: { id: `c${at}`, type: 'group', x: at * 10, y: 0, width: 5, height: 5 },
})

/** The crowd, two hundred ops a batch: every node, then an edge from each to the next. */
export function crowdBatchesForTests(): Message[][] {
  const batches: Message[][] = []
  for (let from = 0; from < 2000; from += 200) {
    batches.push(Array.from({ length: 200 }, (_, at) => crowdBox(from + at)))
  }
  for (let from = 0; from < 2000; from += 200) {
    batches.push(
      Array.from({ length: 200 }, (_, at) => ({
        op: 'edge.add',
        edge: {
          id: `ce${from + at}`,
          from: { node: `c${from + at}` },
          to: { node: `c${(from + at + 1) % 2000}` },
        },
      })),
    )
  }
  return batches
}

const at = (ids: Ids, path: string): string => ids[path] ?? ''

/** A batch, applied, on one of the boards `ids` names. */
const on =
  (ids: Ids, path: string) =>
  (ops: Message[], more: Message = {}): Message => ({
    workspaceId: W,
    documentId: at(ids, path),
    mode: 'apply',
    ops,
    ...more,
  })

/** A batch, applied, on the crowd's board. */
const crowdOf =
  (crowded: Ids) =>
  (ops: Message[]): Message => ({
    workspaceId: C,
    documentId: at(crowded, 'crowded'),
    mode: 'apply',
    ops,
  })

/** The calls that refuse, each over a board as the build left it (1). */
function refusals1(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    ['a node that is not on the board', board([{ op: 'node.patch', id: 'nope', patch: { x: 1 } }])],
    ['a locked node patched', board([{ op: 'node.patch', id: 'L', patch: { x: 1 } }])],
    [
      'a label for a file node',
      board([{ op: 'node.patch', id: 'f1', patch: { label: 'no room' } }]),
    ],
    [
      'within a node that is no group',
      board([{ op: 'node.patch', within: 't1', patch: { x: 1 } }]),
    ],
    ['within a group nothing is in', board([{ op: 'node.patch', within: 'g2', patch: { x: 1 } }])],
    ['within a group no board holds', board([{ op: 'node.lock', within: 'gone', locked: true }])],
    ['every node, one of them locked', board([{ op: 'node.patch', all: true, patch: { y: 1 } }])],
    ['a locked node removed', board([{ op: 'node.remove', id: 'L' }])],
    ['a node a locked edge ends at', board([{ op: 'node.remove', id: 't2' }])],
    ['every node removed', board([{ op: 'node.remove', all: true }])],
    [
      'a splice of a file node',
      board([{ op: 'node.splice', id: 'f1', startLine: 0, endLine: 0, replacement: 'x' }]),
    ],
    [
      'a splice of a locked node',
      board([{ op: 'node.splice', id: 'L', startLine: 0, endLine: 0, replacement: 'x' }]),
    ],
    [
      'a splice of no node',
      board([{ op: 'node.splice', id: 'nope', startLine: 0, endLine: 0, replacement: 'x' }]),
    ],
    [
      'a splice past the last line',
      board([{ op: 'node.splice', id: 't1', startLine: 1, endLine: 5, replacement: 'x' }]),
    ],
    [
      'a splice starting past the last line',
      board([{ op: 'node.splice', id: 't1', startLine: 3, endLine: 3, replacement: 'x' }]),
    ],
  ]
}

/** The calls that refuse, each over a board as the build left it (2). */
function refusals2(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a splice that grows the text past its limit',
      board([
        { op: 'node.splice', id: 't1', startLine: 0, endLine: 0, replacement: 'x'.repeat(8190) },
      ]),
    ],
    [
      'an edge id already taken',
      board([{ op: 'edge.add', edge: { id: 'e1', from: { node: 't1' }, to: { node: 't2' } } }]),
    ],
    [
      'an edge named as a line is',
      board([{ op: 'edge.add', edge: { id: 'l1', from: { node: 't1' }, to: { node: 't2' } } }]),
    ],
    [
      'an edge to a node not on the board',
      board([{ op: 'edge.add', edge: { from: { node: 't1' }, to: { node: 'zz' } } }]),
    ],
    [
      'an edge from a node not on the board',
      board([{ op: 'edge.add', edge: { from: { node: 'zz' }, to: { node: 't1' } } }]),
    ],
    ['an edge patch of no edge', board([{ op: 'edge.patch', id: 'nope', patch: { label: 'x' } }])],
    ['a locked edge patched', board([{ op: 'edge.patch', id: 'eL', patch: { label: 'x' } }])],
    [
      'an edge moved to no node',
      board([{ op: 'edge.patch', id: 'e1', patch: { to: { node: 'zz' } } }]),
    ],
    ['a locked edge removed', board([{ op: 'edge.remove', id: 'eL' }])],
    ['an edge removal of no edge', board([{ op: 'edge.remove', id: 'nope' }])],
    ['edges inside an empty group', board([{ op: 'edge.lock', within: 'g2', locked: true }])],
    ['every edge, one of them locked', board([{ op: 'edge.remove', all: true }])],
  ]
}

/** The calls that refuse, each over a board as the build left it (3). */
function refusals3(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a line id already taken',
      board([
        {
          op: 'line.add',
          line: {
            id: 'l1',
            from: { kind: 'point', point: { x: 0, y: 0 } },
            to: { kind: 'point', point: { x: 1, y: 1 } },
          },
        },
      ]),
    ],
    [
      'a line named as an edge is',
      board([
        {
          op: 'line.add',
          line: {
            id: 'e1',
            from: { kind: 'point', point: { x: 0, y: 0 } },
            to: { kind: 'point', point: { x: 1, y: 1 } },
          },
        },
      ]),
    ],
    [
      'a line to a node not on the board',
      board([
        {
          op: 'line.add',
          line: {
            from: { kind: 'point', point: { x: 0, y: 0 } },
            to: { kind: 'node', node: 'zz' },
          },
        },
      ]),
    ],
    ['a line patch of no line', board([{ op: 'line.patch', id: 'nope', patch: { label: 'x' } }])],
  ]
}

/** The calls that refuse, each over a board as the build left it (4). */
function refusals4(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a line moved to no node',
      board([{ op: 'line.patch', id: 'l1', patch: { to: { kind: 'node', node: 'zz' } } }]),
    ],
    ['a line removal of no line', board([{ op: 'line.remove', id: 'nope' }])],
    ['a lock of no node', board([{ op: 'node.lock', id: 'nope', locked: true }])],
    ['a lock of no edge', board([{ op: 'edge.lock', id: 'nope', locked: true }])],
    ['two tidies in a batch', board([{ op: 'tidy' }, { op: 'tidy' }])],
    ['a tidy of a node not on the board', board([{ op: 'tidy', scope: ['t1', 'zz'] }])],
    ['a tidy within a node that is no group', board([{ op: 'tidy', within: 't1' }])],
    [
      'a node id already taken',
      board([{ op: 'node.add', node: { id: 't1', type: 'group', x: 0, y: 0 } }]),
    ],
    [
      'a proposal carrying a lock',
      board([{ op: 'node.lock', id: 't1', locked: true }], { mode: 'propose' }),
    ],
    [
      'a proposal carrying a tidy after a patch',
      board([{ op: 'node.patch', id: 't1', patch: { x: 1 } }, { op: 'tidy' }], {
        mode: 'propose',
      }),
    ],
    [
      'a refusal after an op that applied',
      board([
        { op: 'node.lock', id: 't1', locked: true },
        { op: 'node.patch', id: 'nope', patch: { x: 1 } },
      ]),
    ],
    [
      'a document the workspace does not hold',
      { workspaceId: W, documentId: NOTHING, ops: [{ op: 'tidy' }] },
    ],
    ['a markdown document', { workspaceId: W, documentId: at(ids, 'note'), ops: [{ op: 'tidy' }] }],
  ]
}

/** The calls that refuse, each over a board as the build left it (5). */
function refusals5(ids: Ids, crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  const crowd = crowdOf(crowded)
  return [
    [
      'every node of an empty board',
      {
        workspaceId: W,
        documentId: at(ids, 'empty'),
        ops: [{ op: 'node.lock', all: true, locked: true }],
      },
    ],
    [
      'every edge of an empty board',
      {
        workspaceId: W,
        documentId: at(ids, 'empty'),
        ops: [{ op: 'edge.lock', all: true, locked: true }],
      },
    ],
    [
      'an edge left dangling by what is stored',
      {
        workspaceId: W,
        documentId: at(ids, 'dangling'),
        ops: [{ op: 'node.lock', id: 'd1', locked: true }],
      },
    ],
    [
      'a document id that is no ULID',
      { workspaceId: W, documentId: 'nope', ops: [{ op: 'tidy' }] },
    ],
    ['a mode that is not one', board([{ op: 'tidy' }], { mode: 'maybe' })],
    ['a follow that is no flag', board([{ op: 'tidy' }], { follow: 'yes' })],
    [
      'a node past the canvas ceiling',
      crowd([{ op: 'node.add', node: { type: 'group', x: 0, y: 100 } }]),
    ],
  ]
}

/** The calls that refuse, each over a board as the build left it (6). */
function refusals6(_ids: Ids, crowded: Ids): Asked[] {
  const crowd = crowdOf(crowded)
  return [
    [
      'a line past the edge and line ceiling',
      crowd([
        {
          op: 'line.add',
          line: {
            from: { kind: 'point', point: { x: 0, y: 0 } },
            to: { kind: 'point', point: { x: 1, y: 1 } },
          },
        },
      ]),
    ],
    [
      'a patch of more nodes than a batch may',
      crowd([{ op: 'node.patch', all: true, patch: { color: '2' } }]),
    ],
  ]
}

/** The edits, each changing one root of one board, in the order they land (1). */
function edits1(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    ['a lock', board([{ op: 'node.lock', id: 't1', locked: true }])],
    ['an unlock', board([{ op: 'node.lock', id: 't1', locked: false }])],
    ['an unlock of what is not locked', board([{ op: 'node.lock', id: 't1', locked: false }])],
    [
      'a lock with no mode',
      {
        workspaceId: 'notes',
        documentId: at(ids, 'board'),
        ops: [{ op: 'node.lock', within: 'g1', locked: true }],
      },
    ],
    [
      'an unlock of a group, its members locked',
      board([
        { op: 'node.lock', id: 'm1', locked: false },
        { op: 'node.lock', id: 'm2', locked: false },
      ]),
    ],
    ['an edge lock', board([{ op: 'edge.lock', id: 'e1', locked: true }])],
    ['an edge lock within a group', board([{ op: 'edge.lock', within: 'g1', locked: true }])],
    ['every edge unlocked', board([{ op: 'edge.lock', all: true, locked: false }])],
    ['the locked edge locked again', board([{ op: 'edge.lock', id: 'eL', locked: true }])],
    ['a move', board([{ op: 'node.patch', id: 't2', patch: { x: 320.5, y: 0 } }])],
    [
      'a move nobody watches',
      board([{ op: 'node.patch', id: 't2', patch: { x: 330 } }], { follow: false }),
    ],
    ['a move to where it is', board([{ op: 'node.patch', id: 't2', patch: { x: 330 } }])],
    [
      'a recolour and a resize of a file node',
      board([{ op: 'node.patch', id: 'f1', patch: { color: '3', width: 250, height: 0 } }]),
    ],
    ['a hex colour', board([{ op: 'node.patch', id: 'm1', patch: { color: '#A0b1C2' } }])],
    ['a group relabelled', board([{ op: 'node.patch', id: 'g1', patch: { label: 'Group one' } }])],
    ['every node in a group moved', board([{ op: 'node.patch', within: 'g1', patch: { y: 30 } }])],
  ]
}

/** The edits, each changing one root of one board, in the order they land (2). */
function edits2(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'two patches of one node',
      board([
        { op: 'node.patch', id: 'f1', patch: { x: 10 } },
        { op: 'node.patch', id: 'f1', patch: { y: 210 }, stencil: null },
      ]),
    ],
    [
      'a splice of one line',
      board([{ op: 'node.splice', id: 't1', startLine: 1, endLine: 1, replacement: 'TWO\n2' }]),
    ],
    [
      'a splice of every line',
      board([{ op: 'node.splice', id: 't2', startLine: 0, endLine: 0, replacement: '' }]),
    ],
    [
      'a splice that shortens a long text',
      board([{ op: 'node.splice', id: 't1', startLine: 0, endLine: 3, replacement: 'short' }]),
    ],
    ['an empty group removed', board([{ op: 'node.remove', id: 'g2' }])],
  ]
}

/** The edits, each changing one root of one board, in the order they land (3). */
function edits3(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a file node where it was asked',
      board([
        {
          op: 'node.add',
          node: {
            id: 'nf',
            type: 'file',
            file: 'n.md',
            subpath: '#Top',
            x: 0,
            y: 700,
            width: 180,
            height: 90,
            color: '5',
          },
          within: null,
          stencil: null,
        },
      ]),
    ],
    [
      'nodes placed for their caller',
      board([
        { op: 'node.add', node: { type: 'file', file: 'a.md' } },
        {
          op: 'node.add',
          node: { type: 'group', label: 'Box', background: 'bg.png', backgroundStyle: 'cover' },
        },
        { op: 'node.add', node: { type: 'file', file: 'b.md', width: 90 } },
        { op: 'node.add', node: { type: 'file', file: 'c.md', height: 40 } },
        { op: 'node.add', node: { id: 'n9', type: 'file', file: 'd.md', x: 5 } },
        { op: 'node.add', node: { type: 'group', width: 50, height: 60 } },
      ]),
    ],
  ]
}

/** The edits, each changing one root of one board, in the order they land (4). */
function edits4(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a node placed and then tidied',
      board([
        { op: 'node.add', node: { id: 'q1', type: 'file', file: 'q.md' } },
        { op: 'tidy', scope: ['q1', 'n9'] },
      ]),
    ],
    [
      'an edge with every field',
      board([
        {
          op: 'edge.add',
          edge: {
            id: 'e10',
            from: { node: 't1', side: 'right', end: 'none' },
            to: { node: 't2', side: 'left', end: 'arrow' },
            color: '#00ff00',
            label: 'goes',
            bends: [{ x: 250, y: 50.5 }],
          },
        },
      ]),
    ],
    [
      'an edge given no id',
      board([{ op: 'edge.add', edge: { from: { node: 'f1' }, to: { node: 't2' } } }]),
    ],
  ]
}

/** The edits, each changing one root of one board, in the order they land (5). */
function edits5(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'an edge patched',
      board([
        {
          op: 'edge.patch',
          id: 'e10',
          patch: {
            label: '',
            color: '4',
            to: { node: 'f1' },
            bends: [
              { x: 1, y: 2 },
              { x: 3, y: 4 },
            ],
          },
        },
      ]),
    ],
    ['an edge removed', board([{ op: 'edge.remove', id: 'e10' }])],
    ['the edges inside a group removed', board([{ op: 'edge.remove', within: 'g1' }])],
    [
      'a line with every field',
      board([
        {
          op: 'line.add',
          line: {
            id: 'l9',
            from: { kind: 'node', node: 'f1', side: 'top', end: 'arrow' },
            to: { kind: 'point', point: { x: 5, y: -5 }, end: 'none' },
            color: '1',
            label: 'ink',
            bends: [{ x: 0, y: 0 }],
          },
        },
      ]),
    ],
  ]
}

/** The edits, each changing one root of one board, in the order they land (6). */
function edits6(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  const plain = on(ids, 'plain')
  return [
    [
      'a line given no id',
      board([
        {
          op: 'line.add',
          line: {
            from: { kind: 'point', point: { x: 0, y: 0 } },
            to: { kind: 'point', point: { x: 1, y: 1 } },
          },
        },
      ]),
    ],
    [
      'a line patched',
      board([
        {
          op: 'line.patch',
          id: 'l9',
          patch: { from: { kind: 'point', point: { x: 9, y: 9 } } },
        },
      ]),
    ],
    ['a line removed', board([{ op: 'line.remove', id: 'l9' }])],
    ['a tidy within a group', board([{ op: 'tidy', within: 'g1' }], { follow: false })],
    ['a tidy of the board', board([{ op: 'tidy' }])],
    ['a tidy of a board that is tidy', board([{ op: 'tidy' }])],
    ['every edge of a board removed', plain([{ op: 'edge.remove', all: true }])],
    ['a node removed', plain([{ op: 'node.remove', id: 'p3' }])],
    ['every node of a board removed', plain([{ op: 'node.remove', all: true }])],
    ['a node on an empty board', plain([{ op: 'node.add', node: { type: 'group' } }])],
    [
      'a board that states no kind, claimed',
      on(ids, 'unkinded')([{ op: 'node.lock', id: 'u1', locked: false }]),
    ],
  ]
}

/** The edits, each changing one root of one board, in the order they land (7). */
function edits7(_ids: Ids, crowded: Ids): Asked[] {
  return [
    [
      'a lock past the ceiling, the board no larger',
      {
        workspaceId: C,
        documentId: at(crowded, 'crowded'),
        ops: [{ op: 'node.lock', id: 'c0', locked: true }],
      },
    ],
  ]
}

/** A batch proposed on one of the boards `ids` names: no mode, unless `more` gives one. */
const proposedOn =
  (ids: Ids, path: string) =>
  (ops: Message[], more: Message = {}): Message => ({
    workspaceId: W,
    documentId: at(ids, path),
    ops,
    ...more,
  })

/** The proposals, each storing a change beside the content and writing no board (1). */
function proposals1(ids: Ids, _crowded: Ids): Asked[] {
  const board = proposedOn(ids, 'board')
  return [
    ['a proposal by default', board([{ op: 'node.patch', id: 't1', patch: { x: 5 } }])],
    [
      'a proposal continued, its change replaced',
      board(
        [
          { op: 'node.patch', id: 't1', patch: { x: 6, color: '2' } },
          { op: 'edge.add', edge: { from: { node: 'f1' }, to: { node: 't2' } } },
        ],
        { mode: 'propose', proposalId: 'p1', author: 'claude-code/2.1' },
      ),
    ],
    [
      'a proposal under a new id, by an author',
      board(
        [
          { op: 'node.add', node: { type: 'file', file: 'proposed.md' } },
          { op: 'node.add', node: { id: 'pg', type: 'group', label: 'P', x: 0, y: 1200 } },
          {
            op: 'line.add',
            line: {
              from: { kind: 'node', node: 't2' },
              to: { kind: 'point', point: { x: 9, y: 9 } },
              label: 'ink',
            },
          },
          { op: 'node.splice', id: 't1', startLine: 0, endLine: 0, replacement: 'proposed' },
        ],
        { mode: 'propose', proposalId: 'mine', author: 'claude-code/2.1' },
      ),
    ],
  ]
}

/** The proposals, each storing a change beside the content and writing no board (2). */
function proposals2(ids: Ids, crowded: Ids): Asked[] {
  const board = proposedOn(ids, 'board')
  return [
    [
      'a proposal of removals and patches',
      board([
        { op: 'node.remove', id: 'lk' },
        { op: 'line.remove', id: 'l1' },
        { op: 'edge.patch', id: 'e5', patch: { label: 'via', to: { node: 't2', end: 'arrow' } } },
        {
          op: 'line.patch',
          id: 'l2',
          patch: { color: '3', to: { kind: 'point', point: { x: -90, y: 40 } } },
        },
        { op: 'node.patch', id: 'g1', patch: { label: 'Renamed', y: 1 } },
      ]),
    ],
    [
      'a proposal that would change nothing',
      board(
        [
          { op: 'node.add', node: { id: 'gone', type: 'group', x: 0, y: 0 } },
          { op: 'node.remove', id: 'gone' },
        ],
        { mode: 'propose' },
      ),
    ],
    [
      'a proposal past the open-change ceiling',
      {
        workspaceId: C,
        documentId: at(crowded, 'crowded'),
        mode: 'propose',
        ops: [{ op: 'edge.remove', all: true }],
      },
    ],
    [
      'a third proposal minted, nobody following',
      board([{ op: 'node.patch', id: 'f1', patch: { x: 2 } }], { follow: false }),
    ],
    ['a proposal id on a batch that applies', board([{ op: 'tidy' }], { proposalId: 'p1' })],
    ['an author on a batch that applies', board([{ op: 'tidy' }], { author: 'claude-code/2.1' })],
  ]
}

/** A file node of 100 by 50 where it was asked, in the group `within` names when it names one. */
const fileAt = (id: string, x: number, y: number, within?: string): Message => ({
  op: 'node.add',
  node: { id, type: 'file', file: `${id}.md`, x, y, width: 100, height: 50 },
  ...(within === undefined ? {} : { within }),
})

/** Nodes placed inside groups, each changing the nodes of one board alone (1). */
function placements1(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  const sized = (width: number, height: number): Message => ({
    op: 'node.add',
    node: { type: 'file', file: 'packed.md', width, height },
    within: 'pk',
  })
  return [
    [
      'a node placed inside a group',
      board([{ op: 'node.add', node: { type: 'file', file: 'in.md' }, within: 'g1' }]),
    ],
    [
      'nodes packed inside a group, in rows around what it holds',
      board([
        {
          op: 'node.add',
          node: { id: 'pk', type: 'group', x: 2000, y: 0, width: 500, height: 260 },
        },
        fileAt('pin', 2100, 50, 'pk'),
        sized(150, 60),
        sized(200, 100),
        sized(120, 40),
        sized(300, 80),
        sized(90, 30),
        sized(100, 50),
      ]),
    ],
    ['a node positioned past a group, the group grown', board([fileAt('far', 2550, 300, 'pk')])],
    ['a node positioned before a group', board([fileAt('early', 1990, 10, 'pk')])],
    ['a node positioned above a group', board([fileAt('high', 2010, -10, 'pk')])],
    ['a node within a node that is no group', board([fileAt('x1', 0, 0, 't1')])],
    [
      'a group that would grow into a neighbour',
      board([
        {
          op: 'node.add',
          node: { id: 'wg', type: 'group', x: 3000, y: 0, width: 100, height: 100 },
        },
        fileAt('wn', 3200, 0),
        {
          op: 'node.add',
          node: { id: 'wide', type: 'file', file: 'w.md', x: 3050, y: 50, width: 300, height: 20 },
          within: 'wg',
        },
      ]),
    ],
    [
      'a group too far from the origin to place inside',
      board([
        {
          op: 'node.add',
          node: { id: 'fg', type: 'group', x: 1e21, y: 0, width: 100, height: 100 },
        },
        { op: 'node.add', node: { type: 'file', file: 'f.md' }, within: 'fg' },
      ]),
    ],
  ]
}

/** Nodes placed inside groups, each changing the nodes of one board alone (2). */
function placements2(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    ['a group locked', board([{ op: 'node.lock', id: 'pk', locked: true }])],
    ['a locked group too small for a node', board([fileAt('more', 2600, 400, 'pk')])],
    ['a group unlocked', board([{ op: 'node.lock', id: 'pk', locked: false }])],
    [
      'a group at the cursor put around its members',
      board([
        fileAt('ra1', 5000, 0),
        fileAt('ra2', 5200, 0),
        { op: 'node.add', node: { id: 'ar', type: 'group', width: 100 } },
        { op: 'region.set', within: 'ar', nodes: ['ra1', 'ra2'] },
      ]),
    ],
    [
      'a positioned node in a group at the cursor',
      board([
        { op: 'node.add', node: { id: 'cg', type: 'group' } },
        fileAt('cn', 6000, 100, 'cg'),
        fileAt('cm', 5800, 300, 'cg'),
      ]),
    ],
    [
      'a region bringing a member in',
      board([{ op: 'region.set', within: 'ar', nodes: ['ra1', 'ra2', 'nf', 'nf'] }]),
    ],
    [
      'a region dropping a member',
      board([{ op: 'region.set', within: 'ar', nodes: ['ra1', 'nf'] }]),
    ],
    [
      'a region that changes nothing',
      board([{ op: 'region.set', within: 'ar', nodes: ['nf', 'ra1'] }]),
    ],
  ]
}

/** Nodes placed inside groups, and what `region.set` refuses (3). */
function placements3(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  const region = (nodes: string[], more: Message = {}): Message => ({
    op: 'region.set',
    within: 'ar',
    nodes,
    ...more,
  })
  return [
    ['a region naming its own group', board([region(['ar'])])],
    ['a region naming a node not on the board', board([region(['ra1', 'zz'])])],
    [
      'a region over a group that is no group',
      board([{ op: 'region.set', within: 't1', nodes: [] }]),
    ],
    [
      'a region dropping a locked member',
      board([{ op: 'node.lock', id: 'ra1', locked: true }, region(['nf'])]),
    ],
    ['a region moving a locked node in', board([region(['ra1', 'nf', 'L'])])],
    [
      'a region keeping an edge not on the board',
      board([region(['ra1', 'nf'], { edges: ['zz'] })]),
    ],
    ['a region keeping an edge that leaves it', board([region(['ra1', 'nf'], { edges: ['e1'] })])],
    [
      'a region stranding a locked edge',
      board([
        { op: 'edge.add', edge: { id: 're', from: { node: 'ra1' }, to: { node: 'nf' } } },
        { op: 'edge.lock', id: 're', locked: true },
        region(['nf']),
      ]),
    ],
    [
      'an edge between members',
      board([{ op: 'edge.add', edge: { id: 'rk', from: { node: 'ra1' }, to: { node: 'nf' } } }]),
    ],
    ['a region keeping its edges when it lists none', board([region(['ra1', 'nf'])])],
    ['a region keeping no edge', board([region(['ra1', 'nf'], { edges: [] })])],
  ]
}

/** Groups at the cursor put around members, and what is a wall to them (4). */
function placements4(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a group at the cursor that would reach a bystander',
      board([
        { op: 'node.add', node: { id: 'bw', type: 'group' } },
        { op: 'region.set', within: 'bw', nodes: ['ra1', 'cn'] },
      ]),
    ],
    [
      'groups at the cursor are no walls to each other',
      board([
        fileAt('qa', -20000, 100000),
        fileAt('qb', -19500, 100000),
        { op: 'node.add', node: { id: 'ug1', type: 'group', height: 500 } },
        { op: 'node.add', node: { id: 'ug2', type: 'group' } },
        { op: 'region.set', within: 'ug1', nodes: ['qb'] },
      ]),
    ],
    [
      'a group at the cursor put around members of a group it nests in',
      board([
        { op: 'node.add', node: { id: 'ng', type: 'group' } },
        { op: 'region.set', within: 'ng', nodes: ['pin', 'n7'] },
      ]),
    ],
  ]
}

/** What the Rust ops layer leaves pending, last (1). */
function pending1(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    ['a stencil', board([{ op: 'node.patch', id: 'f1', patch: {}, stencil: 'visual.datastore' }])],
    [
      'facets on an edge',
      board([{ op: 'edge.patch', id: 'e1', patch: { facets: { 'other.x/v1': { a: 1 } } } }]),
    ],
    [
      'a link node',
      board([{ op: 'node.add', node: { type: 'link', url: 'https://example.com/b' } }]),
    ],
    ['ops that are no list', board([{ op: 'tidy' }], { ops: 'tidy' })],
    ['no ops', board([])],
    ['an op this tool does not take', board([{ op: 'comment.add', id: 'x' }])],
    [
      'a splice whose lines run backwards',
      board([{ op: 'node.splice', id: 't1', startLine: 2, endLine: 1, replacement: '' }]),
    ],
    [
      'a facets stored in an order only npm loro knows',
      {
        workspaceId: W,
        documentId: at(ids, 'wide'),
        ops: [{ op: 'node.lock', id: 'w', locked: true }],
      },
    ],
    [
      'a text node, which a measurer sizes',
      board([{ op: 'node.add', node: { type: 'text', text: 'new' } }]),
    ],
    [
      'a text node resized, which a measurer judges',
      board([{ op: 'node.patch', id: 't1', patch: { width: 90 } }]),
    ],
    [
      'a region set dropping a member and its edge, two roots',
      board([{ op: 'region.set', within: 'g1', nodes: ['m1'] }]),
    ],
  ]
}

/** What the Rust ops layer leaves pending, last (2). */
function pending2(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a proposal on a board that states no kind, two roots',
      {
        workspaceId: W,
        documentId: at(ids, 'unclaimed'),
        mode: 'propose',
        ops: [{ op: 'node.patch', id: 'u1', patch: { x: 3 } }],
      },
    ],
    [
      'a lock on a board that states no kind, two roots',
      {
        workspaceId: W,
        documentId: at(ids, 'unclaimed'),
        ops: [{ op: 'node.lock', id: 'u1', locked: true }],
      },
    ],
    ['a node its edges go with', board([{ op: 'node.remove', id: 't1' }])],
    [
      'a lock and a move, two roots',
      board([
        { op: 'node.lock', id: 't2', locked: true },
        { op: 'node.patch', id: 'f1', patch: { x: 1 } },
      ]),
    ],
    [
      'a node and an edge, two roots',
      board([
        { op: 'node.add', node: { id: 'z1', type: 'group', x: 0, y: 900 } },
        { op: 'edge.add', edge: { from: { node: 'z1' }, to: { node: 'f1' } } },
      ]),
    ],
  ]
}

/** Every recorded call, the answered first and the pending last. */
export function calls(record: Message): Asked[] {
  const ids = record.ids as Ids
  const crowded = record.crowded as Ids
  return [
    ...refusals1(ids, crowded),
    ...refusals2(ids, crowded),
    ...refusals3(ids, crowded),
    ...refusals4(ids, crowded),
    ...refusals5(ids, crowded),
    ...refusals6(ids, crowded),
    ...edits1(ids, crowded),
    ...edits2(ids, crowded),
    ...edits3(ids, crowded),
    ...edits4(ids, crowded),
    ...edits5(ids, crowded),
    ...edits6(ids, crowded),
    ...edits7(ids, crowded),
    ...proposals1(ids, crowded),
    ...proposals2(ids, crowded),
    ...placements1(ids, crowded),
    ...placements2(ids, crowded),
    ...placements3(ids, crowded),
    ...placements4(ids, crowded),
    ...pending1(ids, crowded),
    ...pending2(ids, crowded),
  ]
}
