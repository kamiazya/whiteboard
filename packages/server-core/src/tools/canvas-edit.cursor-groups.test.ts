// A group the batch put at the cursor: what a locked one, a removed one and one
// still holding nothing do when a position is chosen in them.

import { textNode } from '@kamiazya/whiteboard-model/test-utils'
import { describe, expect, test } from 'vitest'
import { FakeDocumentStore } from '../test-utils/fake-document-store.js'
import { readStoredDocument } from '../test-utils/stored-document.js'
import { DOCUMENT_ID, EMPTY, makeDeps, seedCanvas, WORKSPACE_ID } from './_test-canvas-edit.js'
import { createCanvasEditTool } from './canvas-edit.js'

describe('wb_canvas_edit — groups placed at the cursor', () => {
  test('a locked group placed at the cursor keeps its box when a positioned member is added within it', async () => {
    const store = new FakeDocumentStore()
    await seedCanvas(store, EMPTY)
    const tool = createCanvasEditTool(makeDeps(store))

    await expect(
      tool.execute({
        workspaceId: WORKSPACE_ID,
        documentId: DOCUMENT_ID,
        mode: 'apply',
        ops: [
          { op: 'node.add', node: { id: 'g', type: 'group', label: 'Held' } },
          { op: 'node.lock', id: 'g', locked: true },
          {
            op: 'node.add',
            within: 'g',
            node: {
              type: 'file',
              id: 'far',
              file: 'far.md',
              x: 5000,
              y: 5000,
              width: 50,
              height: 50,
            },
          },
        ],
      }),
    ).rejects.toThrow(/"g" is locked/)
  })

  test('a locked group placed at the cursor is not reshaped around the members region.set lists', async () => {
    const store = new FakeDocumentStore()
    await seedCanvas(store, {
      nodes: [textNode({ id: 'a', x: 5000, y: 5000, width: 50, height: 50, text: 'A' })],
      edges: [],
    })
    const tool = createCanvasEditTool(makeDeps(store))

    await expect(
      tool.execute({
        workspaceId: WORKSPACE_ID,
        documentId: DOCUMENT_ID,
        mode: 'apply',
        ops: [
          { op: 'node.add', node: { id: 'g', type: 'group', label: 'Held' } },
          { op: 'node.lock', id: 'g', locked: true },
          { op: 'region.set', within: 'g', nodes: ['a'] },
        ],
      }),
    ).rejects.toThrow(/"g" is locked/)
  })

  test('a group removed and added again is no longer cursor-placed, so a member before its top-left is refused', async () => {
    const store = new FakeDocumentStore()
    await seedCanvas(store, EMPTY)
    const tool = createCanvasEditTool(makeDeps(store))

    await expect(
      tool.execute({
        workspaceId: WORKSPACE_ID,
        documentId: DOCUMENT_ID,
        mode: 'apply',
        ops: [
          { op: 'node.add', node: { id: 'g', type: 'group', label: 'First' } },
          { op: 'node.remove', id: 'g' },
          {
            op: 'node.add',
            node: {
              id: 'g',
              type: 'group',
              label: 'Second',
              x: 1000,
              y: 1000,
              width: 300,
              height: 300,
            },
          },
          {
            op: 'node.add',
            within: 'g',
            node: { type: 'file', id: 'a', file: 'a.md', x: 0, y: 0, width: 50, height: 50 },
          },
        ],
      }),
    ).rejects.toThrow(/would not be inside "g"/)
  })

  test('a cursor-placed group with no members refuses to enclose a bystander its box already covered', async () => {
    const store = new FakeDocumentStore()
    await seedCanvas(store, EMPTY)
    const tool = createCanvasEditTool(makeDeps(store))

    await expect(
      tool.execute({
        workspaceId: WORKSPACE_ID,
        documentId: DOCUMENT_ID,
        mode: 'apply',
        ops: [
          { op: 'node.add', node: { id: 'g', type: 'group', width: 200, height: 200 } },
          {
            op: 'node.add',
            node: { type: 'file', id: 'a', file: 'a.md', x: 100, y: 100, width: 50, height: 50 },
          },
          {
            op: 'node.add',
            node: { type: 'file', id: 'b', file: 'b.md', x: 80, y: 80, width: 10, height: 10 },
          },
          { op: 'region.set', within: 'g', nodes: ['a'] },
        ],
      }),
    ).rejects.toThrow(/would reach "b"/)
  })
  test('a locked group placed around its members takes a member that fits its box, whatever the rounding', async () => {
    const store = new FakeDocumentStore()
    await seedCanvas(store, EMPTY)
    const tool = createCanvasEditTool(makeDeps(store))

    const result = await tool.execute({
      workspaceId: WORKSPACE_ID,
      documentId: DOCUMENT_ID,
      mode: 'apply',
      ops: [
        {
          op: 'node.add',
          node: { id: 'g', type: 'group', label: 'Held', width: 123.45, height: 300 },
        },
        {
          op: 'node.add',
          within: 'g',
          node: { type: 'file', id: 'a', file: 'a.md', x: 50.1, y: 40, width: 20, height: 10 },
        },
        { op: 'node.lock', id: 'g', locked: true },
        {
          op: 'node.add',
          within: 'g',
          node: { type: 'file', id: 'b', file: 'b.md', x: 70.1, y: 100, width: 10, height: 10 },
        },
      ],
    })

    expect(result.touched.nodes).toContain('b')
    const { canvas } = await readStoredDocument(makeDeps(store), WORKSPACE_ID, DOCUMENT_ID)
    expect(canvas.nodes.find((node) => node.id === 'g')?.width).toBe(123.45)
  })
})
