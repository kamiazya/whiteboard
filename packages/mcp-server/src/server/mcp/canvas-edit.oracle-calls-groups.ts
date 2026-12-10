/**
 * The calls `canvas-edit.oracle.test.ts` records after the edits and before
 * what is left pending: the proposals, each growing a board's proposals plane
 * alone, and the placements inside groups, each changing the nodes of one
 * board alone (or the edges, for a region that keeps none) or refusing.
 */

import { type Asked, at, C, type Ids, type Message, on, W } from './canvas-edit.oracle-board.js'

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
  ]
}

/** Nodes placed inside groups, and where growth stops (1b). */
function placements1b(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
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

/** Groups at the cursor a batch locks or removes, and the placements refused for it (5). */
function placements5(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'empty')
  const held = (): Message[] => [
    { op: 'node.add', node: { id: 'lg', type: 'group' } },
    { op: 'node.lock', id: 'lg', locked: true },
  ]
  return [
    [
      'a positioned node within a locked group at the cursor',
      board([...held(), fileAt('lf', 5000, 5000, 'lg')]),
    ],
    [
      'a region around the members of a locked group at the cursor',
      board([
        ...held(),
        fileAt('lr', 5000, 5000),
        { op: 'region.set', within: 'lg', nodes: ['lr'] },
      ]),
    ],
    [
      'a group removed and added again at a position, a member placed before it',
      board([
        { op: 'node.add', node: { id: 'rg', type: 'group' } },
        { op: 'node.remove', id: 'rg' },
        {
          op: 'node.add',
          node: { id: 'rg', type: 'group', x: 1000, y: 1000, width: 300, height: 300 },
        },
        fileAt('rf', 0, 0, 'rg'),
      ]),
    ],
    [
      'a region around one of two nodes a cursor group already covered',
      board([
        { op: 'node.add', node: { id: 'wg2', type: 'group', width: 200, height: 200 } },
        {
          op: 'node.add',
          node: { id: 'wa', type: 'file', file: 'wa.md', x: 100, y: 100, width: 50, height: 50 },
        },
        {
          op: 'node.add',
          node: { id: 'wb', type: 'file', file: 'wb.md', x: 80, y: 80, width: 10, height: 10 },
        },
        { op: 'region.set', within: 'wg2', nodes: ['wa'] },
      ]),
    ],
  ]
}

/** Every proposal and placement call, in the order they land. */
export function groupCalls(ids: Ids, crowded: Ids): Asked[] {
  return [
    ...proposals1(ids, crowded),
    ...proposals2(ids, crowded),
    ...placements1(ids, crowded),
    ...placements1b(ids, crowded),
    ...placements2(ids, crowded),
    ...placements3(ids, crowded),
    ...placements4(ids, crowded),
    ...placements5(ids, crowded),
  ]
}
