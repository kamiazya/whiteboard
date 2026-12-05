import { EditorView } from '@codemirror/view'
import { act, cleanup, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { BrowserDocumentIndex } from '../lib/browser-document-index.js'
import { clearWhiteboardDb, persistedMarkdownBody } from '../test-utils/browser-document.js'
import '../index.css'
import { renderPage } from '../test-utils/daemon-page-harness.js'
import { claimIsolatedWhiteboardDb } from '../test-utils/isolated-whiteboard-db.js'
import { seedIdbDocument } from '../test-utils/seed-idb-document.js'

claimIsolatedWhiteboardDb('browserdocumentpage-undo-outside-editor')

vi.mock('../components/spatial-editor/index.js', () => ({
  SpatialEditor: () => <div data-testid="mock-spatial-editor" />,
}))

const { BrowserDocumentPage } = await import('./BrowserDocumentPage.js')

const saveState = () =>
  document.querySelector('[data-testid="persistence-state"]')?.getAttribute('data-save-state')

/** The editor's text, without the placeholder an empty body shows. */
function editorText(): string | undefined {
  const content = document.querySelector('.cm-content')?.cloneNode(true) as HTMLElement | undefined
  content?.querySelectorAll('.cm-placeholder').forEach((el) => {
    el.remove()
  })
  return content?.textContent ?? undefined
}

describe('undo pressed outside the note editor inside the write window', () => {
  beforeEach(async () => {
    await clearWhiteboardDb()
  })
  afterEach(() => {
    cleanup()
  })

  it('leaves the editor, the saved state and the keeper holding the same body', async () => {
    const store = new BrowserDocumentIndex()
    const documentId = await seedIdbDocument({ path: 'note', kind: 'markdown', makeDefault: true })
    renderPage(<BrowserDocumentPage store={store} />)
    const editable = await waitFor(() => {
      const el = document.querySelector('[contenteditable="true"]')
      expect(el).not.toBeNull()
      return el as HTMLElement
    })
    // The save state is published beside the header, which can mount after the
    // editor takes focus; the window below reads it with no wait in between.
    await waitFor(
      () => {
        expect(document.activeElement).toBe(editable)
        expect(saveState()).toBe('saved')
      },
      { timeout: 30_000 },
    )

    // From the edit to the undo is one synchronous run, so the 300ms write
    // window cannot close inside it. A `userEvent` action is a CDP round trip
    // of 130-400ms under load, and fake timers do not stop the clock across
    // one: vitest's browser client advances them while a command is in flight.
    const view = EditorView.findFromDOM(editable)
    expect(view).not.toBeNull()
    act(() => {
      view?.dispatch({ changes: { from: 0, insert: 'bbb' }, userEvent: 'input.type' })
    })
    // Focus leaves the editor, so the press reaches the session's window handler.
    editable.blur()
    // Still inside the write window: a write that had already landed would
    // make the press undo a committed step and this test pass without the
    // case it exists for.
    expect(editorText()).toBe('bbb')
    expect(saveState()).toBe('pending')
    act(() => {
      document.body.dispatchEvent(
        new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true, cancelable: true }),
      )
    })

    await waitFor(
      async () => {
        expect(editorText()).toBe(await persistedMarkdownBody(documentId))
        expect(saveState()).toBe('saved')
      },
      { timeout: 10_000 },
    )
    expect(editorText()).toBe('')
  })
})
