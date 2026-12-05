/**
 * The calls `canvas-edit.oracle.test.ts` records after the placements inside
 * groups and before what is left pending: the SDK's refusals of ops, then a
 * link node, facets on an op and a stencil.
 *
 * A stencil writes several facets onto a node, and a board read back after
 * that spells them in the order of npm loro's hash map, so each stencil that
 * lands is on a board no later answered call reads: `empty`, `plain`, then
 * `board` last.
 */

import { type Asked, type Ids, type Message, on } from './canvas-edit.oracle-board.js'

const tidy = { op: 'tidy' }

/** The SDK's refusals of the ops themselves, which move nothing (1). */
function sdkRefusals1(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  const without = (more: Message): Message => {
    const { ops: _ops, ...rest } = board([tidy])
    return { ...rest, ...more }
  }
  return [
    ['ops that are no list', board([tidy], { ops: 'tidy' })],
    ['no ops', board([])],
    ['ops missing', without({})],
    ['ops that are a number', board([tidy], { ops: 3 })],
    ['ops that are an object', board([tidy], { ops: {} })],
    ['ops that are an empty text', board([tidy], { ops: '' })],
    ['ops that are a text past a call', board([tidy], { ops: 'x'.repeat(201) })],
    ['ops that are true', board([tidy], { ops: true })],
    ['more ops than a call takes', board(Array.from({ length: 201 }, () => tidy))],
    ['ops that are an object of length zero', board([tidy], { ops: { length: 0 } })],
    ['ops that are an object with a long length', board([tidy], { ops: { length: 201 } })],
    ['ops whose length is a text', board([tidy], { ops: { length: '0' } })],
    [
      'more ops than a call takes, none an object',
      board([tidy], { ops: Array.from({ length: 201 }, () => 'tidy') }),
    ],
    [
      'more ops than a call takes, each with a stray key',
      board(Array.from({ length: 201 }, () => ({ op: 'tidy', stray: 1 }))),
    ],
  ]
}

/** The SDK's refusals of the ops themselves, which move nothing (2). */
function sdkRefusals2(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  const backwards = { op: 'node.splice', id: 't1', startLine: 2, endLine: 1, replacement: '' }
  return [
    ['an op this tool does not take', board([{ op: 'comment.add', id: 'x' }])],
    ['a comment verb that names no thread', board([tidy, { op: 'comment.resolve' }])],
    ['an op that is no object', board([tidy], { ops: ['tidy'] })],
    ['an op of a verb no tool has', board([{ op: 'node.frob', id: 'x' }])],
    ['an op naming no verb', board([{ id: 'x' }])],
    ['an op whose verb is no text', board([{ op: 3 }])],
    ['an op that is null', board([tidy], { ops: [null] })],
    ['a splice whose lines run backwards', board([backwards])],
    ['two ops refused at once', board([backwards, tidy, { op: 'comment.add' }])],
  ]
}

/** Link nodes: one placed by the cursor, one where asked, one refused. */
function links(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a link node',
      board([{ op: 'node.add', node: { type: 'link', url: 'https://example.com/b' } }]),
    ],
    [
      'a link node where asked, coloured',
      board([
        {
          op: 'node.add',
          node: { id: 'lk2', type: 'link', url: 'mailto:a@example.com', x: 0, y: 700, color: '5' },
        },
      ]),
    ],
    [
      'a link whose url does not parse',
      board([{ op: 'node.add', node: { type: 'link', url: 'example.com/b' } }]),
    ],
    [
      'a link whose host is a space',
      board([{ op: 'node.add', node: { type: 'link', url: 'http://a b/' } }]),
    ],
  ]
}

/** Facets an op carries, judged as `wb_facet_set` judges them (1). */
function facets1(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'facets on an edge',
      board([{ op: 'edge.patch', id: 'e1', patch: { facets: { 'other.x/v1': { a: 1 } } } }]),
    ],
    [
      'facets on a node added',
      board([
        {
          op: 'node.add',
          node: {
            id: 'fz',
            type: 'file',
            file: 'fz.md',
            facets: { 'visual.shape/v0': { kind: 'cylinder' } },
          },
        },
      ]),
    ],
  ]
}

/** Facets an op carries, judged as `wb_facet_set` judges them (2). */
function facets2(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'facets on a line added',
      board([
        {
          op: 'line.add',
          line: {
            id: 'lf',
            from: { kind: 'point', point: { x: 0, y: 0 } },
            to: { kind: 'node', node: 'fz' },
            facets: { 'other.ink/v2': { w: 2 } },
          },
        },
      ]),
    ],
    [
      'facets naming a stencil, the workspace keeping no library',
      board([
        { op: 'node.patch', id: 'fz', patch: { x: 10 } },
        {
          op: 'node.add',
          node: {
            id: 'fs',
            type: 'group',
            x: 0,
            y: 900,
            facets: { 'visual.stencil/v0': { stencil: 'visual.queue' } },
          },
        },
      ]),
    ],
  ]
}

/** Facets an op carries, judged as `wb_facet_set` judges them (3). */
function facets3(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'facets a node may carry, on an edge',
      board([
        { op: 'edge.patch', id: 'e1', patch: { facets: { 'visual.shape/v0': { kind: 'oval' } } } },
      ]),
    ],
    [
      'facets whose payload the schema refuses',
      board([
        {
          op: 'node.add',
          node: { type: 'group', facets: { 'visual.shape/v0': { kind: 'blob' } } },
        },
      ]),
    ],
    [
      'facets that delete their only key, on a node added',
      board([{ op: 'node.add', node: { type: 'group', y: 1000, facets: { 'other.z/v1': null } } }]),
    ],
    [
      'facets of an edge emptied',
      board([{ op: 'edge.patch', id: 'e1', patch: { facets: { 'other.x/v1': null } } }]),
    ],
    [
      'facets on an edge, proposed',
      board([{ op: 'edge.patch', id: 'e3', patch: { facets: { 'other.y/v1': { b: 3 } } } }], {
        mode: 'propose',
      }),
    ],
  ]
}

/** Stencils: refused, named as none, and dressing a box, each on a board read no more. */
function stencils(ids: Ids, _crowded: Ids): Asked[] {
  const board = on(ids, 'board')
  return [
    [
      'a stencil no plugin registered',
      board([{ op: 'node.patch', id: 'f1', patch: {}, stencil: 'visual.nope' }]),
    ],
    ['a stencil of null', board([{ op: 'node.patch', id: 't2', patch: { y: 1 }, stencil: null }])],
    [
      'a stencil on a node added, its colour named',
      on(
        ids,
        'empty',
      )([
        {
          op: 'node.add',
          node: { id: 's1', type: 'file', file: 's.md', color: '2' },
          stencil: 'visual.datastore',
        },
      ]),
    ],
    [
      'a stencil worn over another, in one batch',
      on(
        ids,
        'plain',
      )([
        {
          op: 'node.add',
          node: { id: 's2', type: 'file', file: 's.md', facets: { 'other.n/v1': { a: 1 } } },
          stencil: 'visual.datastore',
        },
        { op: 'node.patch', id: 's2', patch: { color: '4' }, stencil: 'visual.service' },
      ]),
    ],
    ['a stencil', board([{ op: 'node.patch', id: 'f1', patch: {}, stencil: 'visual.datastore' }])],
  ]
}

/** Every call of this file, in the order recorded. */
export function portedCalls(ids: Ids, crowded: Ids): Asked[] {
  return [
    ...sdkRefusals1(ids, crowded),
    ...sdkRefusals2(ids, crowded),
    ...links(ids, crowded),
    ...facets1(ids, crowded),
    ...facets2(ids, crowded),
    ...facets3(ids, crowded),
    ...stencils(ids, crowded),
  ]
}
