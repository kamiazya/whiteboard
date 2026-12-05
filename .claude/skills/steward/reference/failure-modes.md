# Symptom → verdict

An index, not an explanation. Every entry's reasoning, measurement and fix
lives in `reference/flake-shapes.md` (the flake taxonomy) and
`.claude/rules/integrator-flow.md` (the always-on rules) — this file exists
so a symptom string can be recognised before it is investigated. One entry
points elsewhere, and says so in the row: a test-infrastructure defect with no
PR attached belongs beside the technique, not in the flake taxonomy.

Contents: browser suites · property tests · measured thresholds · environment ·
order effects.

## Browser and jsdom suites

| What you see | Verdict |
|---|---|
| `web-jsdom` tests fail on `object.stream is not a function` | Wrong Node major. `.node-version` pins 24; on 22 undici's `new Response(blobLike)` reaches for `.stream()` on a jsdom `Blob`, which has none. Not a regression, and the diff is unrelated. The same major also fails `packages/search`'s "honours a Prepend" (Unicode table) |
| 2–3 failures in one browser file | Triage the **earliest** only. A timed-out browser test keeps typing into the next one — observed as one test's text shuffled into another's. Re-measure before believing the later failures |
| a character is missing from typed text (an em dash, both spaces present) | Same overrun. Type ASCII in browser tests; a keycode-less character is synthesized separately and is the one that drops |
| a CI browser failure prints `❯ traces ↳ tmp/vitest-traces/<name>.trace.zip` and no source frame | The stack is in that trace, and the failed job uploaded it: `gh run download <run-id> --pattern 'browser-traces-*'` (kept 7 days), then `playwright show-trace` on the file. Read it before re-running with instrumentation. Artifact names: `docs/contributing/testing.md` |
| `Re-optimizing dependencies` anywhere in the log | The tree moved under the running suite. Re-run on a quiet tree |
| every test PASSED and the file exits 1, `NotFoundError: removeChild` | A teardown doing `document.body.innerHTML = ''` while React roots are mounted. Use `cleanup()` |
| "the list does not contain this item" | No list was opened — the trigger was clicked while a menu was still dismissing. Wait for `[role="menu"]` to be gone |
| an assertion reads an empty value that was definitely typed | The element was remounted and the held reference is detached. Query inside the assertion |
| a mutant that switches the feature off leaves its browser test green; the `waitFor`'s first poll already passes | The assertion read a transient before layout settled. Wait for the precondition the assertion relies on (an element's laid-out position) before acting (`waitfor-passes-on-a-transient`) |
| `expected 'saved' to be 'pending'` (or any "still inside the window" assertion) right after an `await userEvent.*` | The action's CDP round trip outlasted an app timer's window under load; fake timers do not help, since `@vitest/browser` advances them while an action is in flight. Open and test the window in one synchronous run (`real-timer-raced-against-userevent`) |
| a remount after a multi-step flow (a delete, a move) opens the wrong thing, seeds a second document, or shows the unreadable-content screen | The test waited for the flow's FIRST observable (the fresh row) and acted while its last write (the pointer) was still landing. Wait for the last write and assert what the next step opened (`wait-on-the-row-not-the-pointer`) |
| `stress-changed-tests` red while both `test-jsdom` shards are green | The two steps split the classes: five fresh processes catch order/module-state flakes, `--repeats=3` catches state carried BETWEEN repetitions of one test. A once-per-process record (a memoised startup attempt) passes the first and fails the second |
| `DocumentPathTakenError … already exists` (or any "already exists" refusal) from the `--repeats=3` step only, on a browser test that seeds fixed paths or ids | The test seeds a fixed identity into a store that outlives it and never resets it, so its own second repetition collides. `beforeEach(clearWhiteboardDb)` (`seeded-identity-without-reset`). Reproduce locally with `node .claude/scripts/stress-changed.mjs` |
| a `web-browser` test fails saying it logged a failure and carried on | Exactly what it says: something was caught and swallowed. The record is in the message; the assertion that would have broken is elsewhere. Claim it with `expectLoggedFailures()` only if the test provokes it on purpose |
| a `web-browser` test fails on `WorkspaceRemovedError … removed from this browser` in a loaded full run only | A background tail from the previous test (once the startup fold; today the index's per-workspace settle, which can mint a record) outlived its unmount and the next `clearWhiteboardDb` deleted the database under it. Give the tail a settle seam `clearWhiteboardDb` awaits (`fold-outlives-unmount`) |
| `smoke:lcp-floor` fails with a median over 1000 ms but a fastest run far under it | Runner noise on a five-run median; rerun once. A minimum over the floor is real: check `smoke:bundle-size`'s critical-path file count first (`lcp-floor-median-noise`) |
| `verify` red at `smoke:pwa-lifecycle` with `timed out waiting for the page to reload onto a controller`, while the same smoke passes locally | A page request landed while Chrome was stopping the old worker, restarting it and dropping the activation; the app now recovers after 10 s and the smoke settles the page first. Read the dump under the message, then `skip-waiting-ignored-on-the-runner` |
| `SQLITE_BUSY: database is locked` from a smoke that runs the stdio agent and the daemon over one data dir (`workspace-coherence.smoke.test.ts`), or a route 500 while another process writes | Not a flake to re-run, and not something `busy_timeout` fixes: libsql's file client waits synchronously, so a timeout freezes the event loop. Store writes wait asynchronously in `store/db/busy-retry.ts` (jittered, 2 s budget, then `DatabaseBusyError` with code `SQLITE_BUSY`), so a BUSY that still surfaces means a holder kept the write lock past the budget: find that process. A refused statement also leaves libsql's shared connection unfinished until it reconnects, which is why the retry reconnects; `write-contention.test.ts` pins both |
| a test times out only under the full suite | An `await import()` of a heavy module inside a test body, or a `React.lazy` page racing a `findBy*` (testing-library's budget is 1000ms), or a click handler's own `await import()` of a module the file does not mock (`handler-lazy-import-race`). Hoist the import |
| an assertion on a global counter or a "most recent" handle | Another test's `SharedWorker` is still alive. Scope every assertion to a handle the test itself minted |
| every test PASSED and the file exits 1, `VITEST_BROWSER_CONNECTION_CLOSED` / `cannot call "resolveManualMock"` | A `vi.mock` factory still resolving when the page closed — `resolveManualMock` awaits the factory. Resolve it inside the test and again in `afterEach`; never by shortening the delay |
| a page reports `This canvas's data could not be read.` as the lone failure | Not the page. A cleanup resolved while its `deleteDatabase` was still `blocked`, so this file started on the previous one's rows. Went through `rename` and twice through `delete-confirm` reading as a missing kebab menu. Fix and measurements: `testing-techniques/resources/isolation-and-state.md` |

## Property tests

| What you see | Verdict |
|---|---|
| `Test timed out in 5000ms ... (with seed=N)` | A **timeout**, not a property failure. `@fast-check/vitest` prints the seed in the test name either way. Do not hunt a counterexample; check whether the code under it got more expensive |
| a genuine shrunk counterexample | **Never a flake**, however random it looks. Reproduce with `withDefaults({ seed })`. A different seed passing means the generator missed the input |
| a reachability/density guard fails intermittently | The generator is too sparse. Denser domain plus a measured floor — never a pinned seed, never fewer assertions |

## Measured thresholds

| What you see | Verdict |
|---|---|
| the two numbers in the message are EQUAL (`expected 50.1 to be less than 50.1`) | The threshold was computed from the same run and the fixture is sitting on its boundary. Not a re-run — find the fixture dimension the ratio divides by, and floor it |
| a measurement assertion that only fails on the SLOWER runner | A growth loop stopping on elapsed alone: the slow machine settles for a smaller fixture, which makes the assertion stricter. Both fixes and the worked pair: `testing-techniques/resources/stability-checks.md` |

## Environment

| What you see | Verdict |
|---|---|
| `expected undefined to be an instance of Error` in an EACCES test | Running as root, where `chmod 000` denies nothing. `CAN_DENY_FILE_READ` probes this; it must be true on CI |
| `compose-figure.test.mjs` fails | ImageMagick absent. Confirm by running `main`'s own copy of that file before calling it a regression |
| a Preview URL contradicts a green test | The service worker is serving the old bundle. Unregister it and clear caches; a reload alone does not swap under `registerType: 'prompt'` |

## Order effects

A flake is only a flake once. The second occurrence of the same shape is a
root-cause lane, not another re-run — and a re-run is legitimate only to
confirm a base-branch failure, after the standing-down comment, or when the
job died before any test body ran.

Isolation proves nothing about the run that flaked: the costliest
`web-browser` test measures 1.5s alone and 30–39s with all 115 browser files
in flight. A mutation check that stays green in isolation has not exonerated
the guard it removed.
