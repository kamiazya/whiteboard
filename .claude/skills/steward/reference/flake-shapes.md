# Flake shapes

The measured taxonomy behind `.claude/rules/integrator-flow.md`'s CI-flakes rules
(a known flake gets one re-run, its second occurrence a root-cause lane, a
parked one is bounded). It lives here and not in the rule because it is read
when a failure needs recognising, not by every session. `reference/failure-modes.md`
is the symptom index into it.

Each shape has a stable NAME — its `###` heading — and a code comment cites a
shape by that name, never by an ordinal: the order here is not the order they
were found in, and a new shape is appended wherever it reads best.
`comment-file-pointers.test.ts` holds both halves, that a cited name resolves
and that no comment sends a reader to the rule file for a shape that moved.

## CI flakes

### property-timeout-reads-as-failure

**Read the property test's MESSAGE before hunting a counterexample.**
`@fast-check/vitest` prints the seed in the test NAME, so a plain per-test
timeout arrives looking exactly like a property failure — `... (with
seed=-867181341)` — and sends you looking for a shrunk input that does not
exist. `Error: Test timed out in 5000ms` means the property never failed;
the runs did not fit the budget. That is a load-dependent budget, like
`in-body-dynamic-import`, and the remedy is `numRuns` (or a budget sized on a
measurement), never a pinned seed. Worth measuring WHY it stopped fitting: one
such timeout was caused by a routing change that made each case 53% more
expensive, so the test was reporting a real cost regression in the code under
it, not noise.

### genuine-property-failure

**A genuine property-test failure is not a flake, however random it looks.** fast-check reports a seed; a different seed passing means the generator did not reach the input, not that the input is fine. Re-running is how a real defect gets waved through — and how it comes back to block an unrelated PR. Reproduce by passing that seed to `withDefaults({ seed })`, read the shrunk counterexample, and then either fix it or exclude the input EXPLICITLY with a comment and a task (never by pinning the seed, and never by weakening the property). One such failure this way turned out to be silent content corruption in the markdown round trip, reached from a PR that touched a different package entirely.

### shared-global-assertions

Timestamp-equality and post-teardown assertions on shared global resources (real home dir, wall clock) are the recurring flake shapes here — reviews should reject new ones.

Two shapes were found by root-causing rather than re-running (the two that
flaked all through 2026-08-14). Neither is a timer: both are a test depending
on the environment being QUIET, which under a full parallel suite it never is.

### lazy-import-race

**A `lazy()` dynamic import racing a `findBy*` query.** `apps/web`'s pages
are `React.lazy` for bundle-size reasons that must not change, so in a test
the chunk's transform-and-load is charged to the query waiting on it —
testing-library's default retry budget is **1000ms**, far tighter than the
per-test timeout that caught `property-timeout-reads-as-failure`. The fix is
the same in kind: move the load into the collection phase by `vi.mock`ing the
page or statically importing it in the test file. `App.test.tsx` already did
this for one page and said so in a comment that counted *"the other three"* — a
fourth was added later, matched neither branch, and flaked for months.
`App.lazy-coverage.test.ts` now enforces the rule by reading both files
(`?raw`, so no `node:fs` in browser-only apps/web), because a count in a
comment goes stale and a guard does not.

### global-counter-vs-live-worker

**A test asserting on a global counter or a "most recent" handle while
another test's worker is still alive.** A `SharedWorker` cannot be
terminated, so earlier tests' workers keep opening streams; anything shaped
like `expect(streamOpens).toBe(1)` or `pushFrame` (a single variable
holding whichever stream opened LAST) reads someone else's traffic as its
own. Scope every assertion to a handle the test itself minted — a document
id, and the stream id correlated from that document's own request — and the
ordering stops mattering. Note the direction: a neighbour opening a stream
BEFORE yours is harmless to a "most recent" handle, and only the LATER open
breaks it, so a reproduction has to get that order right (the first attempt
here did not, and its mutation check passed against the unfixed code).

### in-body-dynamic-import

**`await import()` of a heavy module INSIDE a test body.** It charges the transform-and-load of that whole module graph to the per-test timeout (10s in `mcp-node`), which is ample on an idle machine and the first thing to blow once the full suite runs every project in parallel — aggregate import time there is measured in minutes. It reads as a mysterious load-dependent failure and the message names the test, not the import. Hoist it to a static top-level `import`, where the cost lands in the collection phase that no per-test timeout bounds. A dynamic import is only necessary when the file mocks what it imports (`vi.mock` + top-level `await import` is a different, legitimate shape), so **an in-body `await import()` with no `vi.mock` in the file is the tell**.

### handler-lazy-import-race

**A component's event handler that does `await import()` of a module the test does not mock.** Neither `lazy-import-race` (`React.lazy`) nor `in-body-dynamic-import` (an import in the test body) covers it: the import is in PRODUCTION code, runs on the first click, and its module graph's transform-and-load is charged to whatever the test waits with next — Testing Library's 1000ms `waitFor`/`findBy*` default (`LocalCopiesCard.test.tsx`: 12/12 runs failed under a parallel load, 0/12 after) or the per-test timeout (`PromoteWorkspaceSection.carried.test.tsx`: 10/10 → 1/10, and the timed-out handler ran on into the NEXT test's mocks and failed it too). Fix: a static side-effect `import '<module>'` at the top of the test file, so the load lands in collection and the handler's import resolves from cache; keep the real module unless a sibling test really covers what a mock would hide. Discriminator: the warm import turns the loaded-machine loop green. Tell: a `vi.mock` list that covers some of a handler's `await import()` targets but not all.

### held-element-across-remount

**An element reference held across an action that remounts it.**
(Deliberately NOT scan-guarded: a textual rule for "held reference crosses a
remounting action" flags ~90% false positives — most held references never
cross one. Reader judgement in review, plus `focusEditable`-style
resolver-taking helpers where a site genuinely crosses a remount, is the
standing decision — audit-triage 2026-08-21.) A query
resolves, the page swaps, and the assertion reads a node that is no longer in the document —
reporting the value it had when it was detached. Measured at one such failure:
`held.isConnected=false held.value='' live.value='Fast switch'`. The typing was always fine;
only the node being read was dead, and the message (`expected '' to be 'Fast switch'`) is
indistinguishable from a genuine loss. Query inside the assertion, and resolve the element
from the page that owns it — `/title/i` matched on the outgoing page too, which is how it
bound to the wrong one. Made likelier by anything that speeds up a transition; here it
surfaced when a dropdown became non-modal and stopped waiting out a focus trap.

### timed-out-browser-test-keeps-typing

**The one that multiplies the others: a timed-out browser test
keeps typing.** Vitest abandons the test at `testTimeout`, but the
`userEvent.keyboard` it was awaiting is a real key-event stream into a real
browser and nothing cancels it — so the NEXT test in the file receives the
leftover keystrokes interleaved with its own. Measured:
`'nadn dm oarne  atpyppeinndged line'`, one test's `and an appended line`
shuffled into the previous test's `and more typing`. The victim reads as lost
input, names a test that is not the problem, and hides the one that is. One
overrun therefore fails two or three tests, so **triage the EARLIEST failure
in a file first and re-measure before believing the later ones are real.**
`web-browser`'s budget is 60s for exactly this reason: the overrun is not
merely a slow test, it is a corrupter.

Its companion, from the same run: **type ASCII.** A character with no
keycode (an em dash) is synthesized separately from the plain keystrokes
around it and is the one that goes missing under load — observed as
`'# Hello from an agent  edited here'`, both spaces present and the dash
gone, indistinguishable from an edit that never reached the backend.

### browser-project-in-flight

**Whether the whole browser PROJECT is in flight is itself a variable, and
the only one that mattered here.** The costliest `web-browser` test measured
1.5s with its file alone, 1.6s with the twelve IndexedDB-heavy page files
together, and 30–39s with all 115 browser files running — so an isolated
green proves nothing about the run that flakes, and a mutation check that
stays green in isolation has not exonerated the guard it removed (one did,
against a comment claiming the test would fail *every* run without it).
Two obvious causes were refuted by measurement rather than argument: cutting
`--maxWorkers` to 4 made it WORSE (33–39s, 40% more wall clock), and the
shared-IndexedDB theory died on the twelve-file run.

### seeded-identity-without-reset

**A fixed identity seeded into a persistent store with no per-test reset passes
once and fails its own second repetition.** The store outlives the test —
IndexedDB, OPFS, a data dir — so a test that seeds a fixed document path into
it finds that path already there on the next pass of `--repeats=3`, and the
keeper refuses: `DocumentPathTakenError: Document path "…" already exists`. Five
fresh processes pass it (each process claims a clean database); only the
in-process repeat reaches it, which is why it is first seen red on the PR's
`Repeat changed tests in-process (3x)` step, never in a local single run.
`browser-list-documents-timing.browser.test.ts` was exactly this.

Fix: reset in `beforeEach` (`beforeEach(clearWhiteboardDb)`), not once in
`beforeAll` — a repeat reruns the test body, not the file's setup. A UNIQUE
per-run prefix (a counter folded into the path) is the other safe form.
Reproduce before pushing with `node .claude/scripts/stress-changed.mjs`, which
runs the job's two steps over the files you changed.

### teardown-wipes-dom

**A test's own teardown wiping the DOM out from under React.**
`afterEach(() => { document.body.innerHTML = '' })` leaves React roots
mounted on detached nodes; the NEXT render's reconciler then throws
unhandled `NotFoundError: removeChild ... not a child` — and vitest
reports every test in the file as PASSED while the file exits 1
("Unhandled Errors"). Measured on CI: `Tests 3 passed (3)`, `Errors 4
errors`, job red. Always unmount through testing-library's `cleanup()`;
a raw DOM wipe also races the shared setup's own cleanup, so in
isolation it reproduces only intermittently (1 in 17 reruns) while CI
load makes it reliable.

### environment-teardown-error

**`EnvironmentTeardownError: Cannot load '<module>' ... after the
environment was torn down`.** `teardown-wipes-dom`'s signature, another cause: a
file ended with DYNAMIC imports in flight (App's mount effect, lazy
pages), whose chains are static, so hoisting fixes nothing. The owner is the log's `originated in "<file>"`, not the module
named; mocking that module moves the error. Fixed in `web-jsdom` by
`vitest.setup.ts` awaiting `vi.dynamicImportSettled()`.

### mock-factory-outlives-test

**A `vi.mock` factory that outlives its own test.**
`VITEST_BROWSER_CONNECTION_CLOSED`, `[birpc] rpc is closed, cannot call
"resolveManualMock"`, a stack through playwright's `_onRoute`. The
signature of `teardown-wipes-dom` and `environment-teardown-error` — every
test PASSED, file exits 1 — with a third
cause: **`resolveManualMock` AWAITS the factory**, so it is in flight for
as long as the factory is, and a page closing under a live one blames no
test at all. Measured: a 1500ms factory in a body that finished in 1821ms,
last file in the shard, dead 25ms later. Reproduce by gating the factory
shut and failing one assertion. Resolve it INSIDE the test and await it,
and release it in `afterEach` too, or a failed assertion becomes this
instead of a message naming itself. Gate rather than shorten — the window
is a CONDITION, and a duration can close before the action under test.

### resize-in-fullscreen

**Resizing a window that is in fullscreen.** CDP refuses
(`Browser.setWindowBounds: ... restore it to normal state first`), vitest
never delivers the rejection, and the `await` does not settle — so the test
burns its whole 60s budget and reports `Test timed out in 60000ms`, naming
the test that asked rather than the state that refused, while the reason
arrives separately as an Unhandled Rejection belonging to no test. The
fullscreen is another FILE's, so the victim rotates, passes in isolation and
passes on a re-run of the same commit — two were written off as flakes on
that evidence. `apps/web/src/test-utils/viewport.ts` clears it at the top
document, which sees the owner whichever iframe it is; an `arch-lint` scan
keeps that the only way a test resizes.

### menu-still-dismissing

**Clicking a trigger whose menu is still dismissing.** The click is consumed and
the menu stays shut, so the failure reads as "the list does not contain this item" when no
list was ever opened — and raising the query's timeout only buys a slower identical failure.
Measured: `menus=0 expanded=false connected=true`. Wait for `[role="menu"]` to be gone before
re-opening.

### wait-on-the-row-not-the-pointer

**A test that waits for the observable a flow produces FIRST, then acts on its
half-finished state.** A delete here is four steps: clear the pointer, remove
the row, create the fresh row, repoint. A test that waited for "the store holds
one fresh row" finished between steps three and four — measured with a probe on
31 runs, the pointer was still null in 28 of them. The test then unmounted and
remounted a page, which read no pointer and seeded a SECOND document, ending
with two rows; the test passed, so nothing reported it. The same window, with
the pointer naming a document the index lacked instead of null, was the "The
canvas data could not be read." error screen that failed main three times in
four days. Wait for the LAST write of the flow (here the pointer naming the
row) and assert what the next step opened, not only that it rendered.
Mutation: without the pointer wait, the stronger final assertion failed 4 of 6.

### waitfor-passes-on-a-transient

**A browser test that cannot fail: its `waitFor` is satisfied by the FIRST
poll, read before the layout it is about has happened.** Not a flake in the
red-sometimes sense — the opposite, green always — but it is the same timing
error, and it hides in exactly the files a flake hunt reads. The split view's
scroll-sync test waited for a 600 px diagram fragment to be in the DOM, then
scrolled the source and asserted the marker heading sat near the preview top.
With anchored sync switched off (`preview-geometry.ts`'s anchored branch
forced to `undefined`), the first poll read `markerY 20` — the heading still
sat ABOVE the diagram's laid-out height — and passed; the settled value was
`568.25`. On the real code the polls read `-564`, then `-96`. So the mutant
that disables the feature the test is named for survived it and four sibling
files. Fix: before acting, wait for the precondition the assertion depends on
(here the marker more than 600 px down the preview), so the final `waitFor`
starts from the settled layout. The mutant then fails `expected 568.25 to be
less than 150` every run. The tell is a mutation check, never a red run:
nothing about this shape ever fails on its own.

### real-timer-raced-against-userevent

**A browser test asserts it is still INSIDE an app timer's window after a
`userEvent` action, and under load the action outlasts the window.**
`BrowserDocumentPage.undo-outside-editor` typed `bbb`, left the editor with
`userEvent.click(document.body)`, asserted the save state was still `pending`
inside the 300 ms commit debounce (`COMMIT_DEBOUNCE_MS`), then pressed Ctrl+Z.
It failed on main five times in 14 days, every time `expected 'saved' to be
'pending'`, and the trace says why: `keyboard 'bbb'` 127–143 ms, then the
click alone 349–394 ms. Each `userEvent` call is a CDP round trip, so a slow
runner closes any window shorter than one. Reproduced locally by holding the
test 350 ms after the click (2/3 red, same message; 3/3 at 2500 ms) and by 8
busy loops on 4 cores (1/5 red with no edit).

**Fake timers do not hold the window.** `@vitest/browser`'s action wrapper
checks `vi.isFakeTimers()` and, while a command is in flight, runs a real
`setInterval` that calls `vi.advanceTimersByTime(50)` every 50 ms — so the
faked clock keeps pace with real time across every `userEvent` call, and
`vi.waitFor` / `expect.poll` advance it on each poll too. Measured: the same
test with `setTimeout`/`clearTimeout` faked from before the typing still
failed 8 of 20 runs under 16 busy loops, and a probe on the fake
`clearTimeout` caught the debounce firing from `clock.tick` under
`advanceTimersByTime` called from `@vitest/browser/dist/locators-*.js` during
the click. An injected `await new Promise(...)` delay is NOT that condition —
it advances nothing, so a fake-timer fix passes it while still failing under
real load. Prove such a fix under CPU load, not under an injected sleep.

Fix: put nothing that takes real time between the event that opens the window
and the assertion that relies on it. Here the edit is a CodeMirror
transaction (`EditorView.findFromDOM(...).dispatch`, `userEvent: 'input.type'`,
the path a keystroke ends in) inside `act`, the editor is left with `blur()`,
and the undo is the `keydown` the session's window handler reads (it does not
require a trusted event) — one synchronous run, so the debounce cannot fire
inside it. Taking the latency out exposed what it had been hiding: under load
the save state's hidden fact mounts after the editor takes focus (`expected
undefined to be 'pending'`, 1 of 15), so the test now waits for it to read
`saved` before the window opens. With both: 0 of 20 red under the 16-loop
load, against 4 of 10 red for the old test under the same load, and both
mutants (undo no longer commits the pending body; the handler ignores the
press) still fail it.
Check first that the handler accepts an untrusted event; if it does not, this
shape needs a seam instead.

The tell: an assertion about a window (`pending`, "before the debounce", "still
open") sitting after an `await userEvent.*`. Its quieter cousin passes instead
of failing — a test that fakes timers, types with `userEvent`, and then asserts
what a flush INSIDE the window did can have the window closed under it by the
same advance and pass without the case (`BrowserDocumentPage.note-leave`).

### skip-waiting-ignored-on-the-runner

**The PWA update-lifecycle smoke (`verify`) timed out at "the page to reload
onto a controller": the waiting worker was asked to skip waiting and stayed
`installed`, and the dump showed the old worker `activated` with nothing in
flight on either side.** It is not the Playwright locator click and not the
runner's CPU; both were earlier, wrong, diagnoses. Chrome activates the waiting
worker by first STOPPING the old one. A request from a page that worker still
controls, arriving between StopWorker and OnStopped, restarts it
(OnStopped {Restart:true} after a StartWorkerRequested with purpose
"Fetch Subresource"), and the activation waiting on the stop is dropped: no
SetStatus redundant follows, and the new worker waits for Chrome's 300 s
lame-duck timer. A second SKIP_WAITING does not clear it; unregistering does,
and so does stopping the old worker over DevTools.

The smoke provoked it because the page was still booting: `networkidle`
returns after 1.3 s while the route's lazy chunks are requested until about
3.5 s (loro's WASM initialises in a quiet gap longer than the half second it
waits for). Measured on Chrome 154, one core plus two busy loops: the locator
click failed 6/8; the DOM-click "fix" passed 0/32 on the base smoke only
because it moved the click's timing, and recurred on CI; with the page settled
first (first screen drawn, no request for a second), 0/48 across the
locator-click variant and the final 40-round run. Deterministic proof,
unstarved and with no Playwright click: one page `fetch` 5 to 15 ms after
SKIP_WAITING fails 8/8, none fails 0/6, +40 ms fails 0/4.

The app is fixed too, since a real page can issue that request:
`createUpdateApplier` (`pwa/apply-update.ts`) arms a 10 s deadline when an
update is accepted and falls back to `reloadFresh()` if the page is still alive
when it fires — unless `nothingHeldInTab()` says the tab holds work, in which
case the update stays waiting for the next apply — because a swap that lands reloads the page and takes the timer
with it. The smoke's last scenario accepts an update under a 100 ms burst of
fetches and asserts the page ends on the new worker.

How to see it again: record a browser-level `Tracing` session with the
`ServiceWorker` category (`browser.newBrowserCDPSession()`, `Tracing.start`)
and look for a StartWorkerRequested trace event between StopWorker and OnStopped (Chrome trace event names, not code here). A
step that times out waiting for the page to stop requesting names the in-flight
request; a request left from a dead document is cleared on main-frame
navigation.

### fold-outlives-unmount

**A `web-browser` test fails saying it logged a failure, and the record is
`[browser-backend] startup fold failed; serving what the tree holds
WorkspaceRemovedError: workspace … was removed from this browser`, only in a
loaded full run, passing alone.** The previous test ended on a remount whose
wait can pass before the page finished loading, so its `BrowserBackend`
startup fold kept running past `cleanup()`. The fold listed the legacy rows,
the next test's `beforeEach(clearWhiteboardDb)` deleted the database, and the
fold's record open found a fresh empty database with no registry row. The
warning is correct for what it saw; deleting storage under a running fold is
something only the harness does. `clearWhiteboardDb` awaited
`startupFoldsSettled()` before it deleted, the same settle seam the checkpoint
and index-write tails already had. Seen twice before the fix, in two waves'
full browser runs.

The fold is gone (the browser keeper refuses a pre-tree workspace instead of
folding it), and with it this record. The class is not: `BrowserDocumentIndex`
settles each workspace once before its first document call, and that settle
can mint a record. A `WorkspaceRemovedError` from a minting open in a loaded
full run is this shape again, and the fix is the same — a settle seam
`clearWhiteboardDb` awaits.

### lcp-floor-median-noise

**`smoke:lcp-floor` (`verify`) fails with a median over the 1000 ms floor
while its own fastest run sits far under it** — seen at a 1116 ms median with
a 724 ms minimum, on a branch whose diff could not reach the web app. The
gate is the median of five runs, and on CI their spread is 10–130%, so one
slow runner tips it. Rerun once. A MINIMUM over the floor is a real
regression: read `smoke:bundle-size`'s critical-path FILE count first,
because request count, not bytes, is what moved LCP
(`apps/web/scripts/measure-critical-path.mjs`).
