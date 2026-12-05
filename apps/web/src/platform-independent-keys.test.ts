// @vitest-environment node
/**
 * Guard: no test may drive a BROWSER shortcut whose chord differs per
 * platform.
 *
 * The one that actually bit: `{Control>}a{/Control}` to select a field's
 * contents. Select-all is Cmd+A on macOS and Ctrl+A everywhere else, so
 * that chord selects nothing on a Mac and whatever is typed next appends
 * to the old value instead of replacing it — a failure that looks like a
 * flake, reproduces only on one developer's machine, and passes CI (Linux)
 * forever. `userEvent.clear(el)` drives the field's own selection API and
 * means the same thing everywhere.
 *
 * Scope is deliberately narrow: this bans the chords the BROWSER owns, not
 * the app's own bindings. `{Control>}{Enter}{/Control}` stays legal because
 * the handler behind it accepts `metaKey || ctrlKey`, so the chord already
 * means the same thing on both platforms.
 */
import { describe, expect, it } from 'vitest'
import { stripComments } from './test-utils/strip-comments.js'

const sources = import.meta.glob('./**/*.test.{ts,tsx}', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>

/** Browser-owned chords whose modifier differs between macOS and the rest. */
const PLATFORM_DEPENDENT_CHORDS: readonly { pattern: RegExp; use: string }[] = [
  { pattern: /\{Control>\}a\{\/Control\}/, use: 'userEvent.clear(element)' },
  { pattern: /\{Meta>\}a\{\/Meta\}/, use: 'userEvent.clear(element)' },
]

// Comments are stripped so a test explaining WHY it avoids a chord can name it.
describe('test sources', () => {
  it('reads the tree it claims to', () => {
    // A glob that stops matching reads exactly like a tree with no offenders.
    expect(Object.keys(sources)).toContain('./lib/webmcp/tool-definitions.test.ts')
    expect(Object.keys(sources)).toContain(
      './components/markdown-editor/source-pane-reconcile.browser.test.tsx',
    )
  })

  it('drive no platform-dependent browser shortcut', () => {
    const offenders: string[] = []
    for (const [path, source] of Object.entries(sources)) {
      const code = stripComments(source)
      for (const { pattern, use } of PLATFORM_DEPENDENT_CHORDS) {
        if (pattern.test(code)) offenders.push(`${path}: ${pattern.source} — use ${use}`)
      }
    }
    expect(offenders).toEqual([])
  })
})
