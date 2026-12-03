# Development

Local-checkout setup, the HTTP MCP development loop, and how the repo's committed configs auto-override the published `npx` path.

## Prerequisites

- macOS or Linux. On Windows, work inside WSL2: `build:server` ends in
  `chmod +x`, which `cmd` and PowerShell do not have, and CI runs everything
  on Ubuntu except the extension's native-host smoke, the one job that runs on
  Windows (the daemon itself does support Windows, through a named pipe).
- Node.js **24** — the major `.node-version` pins and CI installs. fnm, mise,
  nodenv and asdf (with legacy version files enabled) read that file; nvm
  reads only `.nvmrc` and Volta only `package.json`'s `volta` key, so with nvm
  run `nvm install 24 && nvm use 24` yourself. Also `pnpm`,
  pinned by `package.json`'s `packageManager` (pnpm@11.12.0): run `corepack enable`
  before `pnpm install`, or an older global pnpm rewrites the lockfile.
  Not a recommendation: `local-node-version.test.ts` fails on any other major,
  because a jsdom `Blob` handed to `new Response` fails on 22 with
  `TypeError: object.stream is not a function` from inside undici, and
  `packages/search`'s "honours a Prepend" fails on its older ICU/Unicode table,
  and neither message names Node or the cause, so a run on the wrong major looks
  like real regressions. A root `globalSetup` prints a banner naming both on any
  project's run and never fails it. (The published package's `engines` is deliberately wider —
  that is what a CONSUMER may run the daemon on, not what this checkout builds
  on.)
- The Rust toolchain (`rust-toolchain.toml`, installed by `rustup`), once, to build the
  core's wasm artifact: `pnpm --filter @kamiazya/whiteboard-core-wasm build:wasm`. The OKF
  Markdown envelope has no TypeScript implementation, so the daemon refuses to start and
  most test projects (`mcp-node`, `codec-node`, `server-core-node`, `web-jsdom` and the
  rest that reach `parseOkf`) fail, naming the artifact, until it is staged. Typecheck,
  lint and the pre-push hook need no Rust.
- A Chromium that Playwright can drive (installed automatically below)
- ImageMagick (`convert`, `identify`) — optional locally, needed by
  `.claude/scripts/compose-figure.test.mjs` (part of `pnpm test:scripts`, and so
  of `pnpm check:local`). Without it that file's ImageMagick-dependent tests
  skip with a message naming what to install, and the rest of `pnpm check:local`
  still runs; **on CI (`CI` set) its absence fails the run**, since `ci.yml`
  installs it for exactly this file. `apt install imagemagick` or
  `brew install imagemagick` to run them locally.

```bash
git clone https://github.com/kamiazya/whiteboard.git
cd whiteboard
pnpm install
pnpm --filter @kamiazya/whiteboard-web exec playwright install --with-deps chromium
```

This installs Playwright's own Chromium, which is what a local browser-mode run uses. **CI mostly does not**: the browser jobs in `.github/workflows/ci.yml` set `WHITEBOARD_CHROME_PATH=/usr/bin/google-chrome-stable`, so CI drives the runner's system Chrome. Two jobs are exceptions: `widget-smoke` runs on Playwright's headless shell while the runner's Chrome 158 crashes on sandboxed srcdoc iframes (the job's comment has the details), and `extension-smokes` runs `smoke:bridge` on Playwright's own Chromium because branded Chrome ignores `--load-extension`. Local and CI therefore execute browser tests in *different* browser builds — worth remembering when a browser test disagrees between them, since the browser itself is one of the variables. Set `WHITEBOARD_CHROME_PATH` locally to match CI when you are chasing exactly that kind of divergence, except for those two jobs: leave it unset there, since they run on Playwright's browsers.

## Recommended: develop against the dev daemon's `/mcp`

For active MCP development, connect Claude Code or Codex to the dev daemon's `/mcp` endpoint through the development stdio proxy rather than wiring the client to the packaged `stdio` entry directly. A `tsx watch` daemon restart does not force the MCP client to reconnect: the proxy retries each request across it.

```bash
pnpm mcp:http:dev
```

The daemon listens on an owner-only Unix socket (a named pipe on Windows) whose path it records as `socketPath` in `<dataDir>/daemon.json`, and on **no TCP port** (ADR-0050). Every development tool reaches it there: the stdio proxy, the `SessionStart` hooks (`ensure-http-dev-daemon.mjs`, `stale-issues.mjs`), the repository's one Claude Code `whiteboard` registration (the main checkout's proxy, which every worktree session shares — and which starts and reads the main checkout's daemon, whatever directory the session was opened in), MCP Inspector (through `pnpm mcp:inspect`, which runs it on the proxy), and the web app (through the development build of the extension; see below).

> **Auto-start:** The repo's `SessionStart` hook (`packages/mcp-server/scripts/dev/ensure-http-dev-daemon.mjs`) reads the daemon record in this checkout's data dir and pings `/api/runtime/ping` over the socket it names. If no daemon is running — no record, or a record a crashed daemon left behind (the rule is below) — it spawns the daemon, and waits until the ping answers, when Claude Code or Codex opens the repo. If the dev server it spawned exits first, it stops waiting at once and prints that server's own last line (the full output is in `tmp/logs/mcp-http-dev.log`); a daemon that is running but slow to answer is waited for, never doubled. If the daemon does not start automatically (hooks disabled, or project not yet trusted), run `pnpm mcp:http:dev` manually in a separate terminal before making MCP calls. A daemon that answers but was started with a different token than `WHITEBOARD_TOKEN` (default `whiteboard-dev`) is reported rather than reused, because it would refuse every request the proxy sends.

> **Data lives in `.dev-data/`, not your real `~/.whiteboard`:** `pnpm dev` and `pnpm mcp:http:dev` (and anything that shells out to either — `mcp:debug:http`, the `SessionStart` hook) run through `packages/mcp-server/scripts/dev/with-dev-data-dir.mjs`, which sets `WHITEBOARD_DATA_DIR` to `<repo root>/.dev-data` unless you already set it yourself. The other commands that open a store set the same directory themselves: `pnpm mcp` and `pnpm mcp:inspect:stdio` (the stdio server from source, `run-source-stdio.mjs`) and `pnpm mcp:http` (the built daemon, `run-built-daemon.mjs`, which refuses to start while a dev daemon is running or starting on that directory — the `SessionStart` hook's, usually — or while a dev wrapper is still waiting under `tsx watch` with its daemon crashed, naming its pid; `pnpm mcp:http:stop` first). This keeps dev canvases, the SQLite metadata DB, and daemon tokens out of the real `~/.whiteboard` a packaged (npm/Docker/stdio) install uses. Launching from a `git worktree` gets that worktree's own `.dev-data` — intentional, so parallel dev-loop lanes never share (or corrupt) each other's canvas data. If you have existing dev data under `~/.whiteboard` from before this change, move its *contents* into `.dev-data` at the repo root — the `SessionStart` hook typically creates an empty `.dev-data/` before you get to this step, so a plain `mv ~/.whiteboard .dev-data` nests the old directory one level too deep (`.dev-data/.whiteboard/whiteboard.db` instead of `.dev-data/whiteboard.db`) and your canvases will look missing. From the repo root:

```bash
mkdir -p .dev-data && mv ~/.whiteboard/* ~/.whiteboard/.[!.]* .dev-data/ 2>/dev/null; rmdir ~/.whiteboard
```

Do this only while no dev daemon is running — an already-running old daemon keeps writing to `~/.whiteboard` until you restart it.

> **Per-worktree sockets:** every worktree reaches its own daemon, because the socket path is a hash of the data dir (`daemonSocketPath`) and every worktree has its own data dir. There is no port to derive, share or collide on.
>
> **The dev daemon never idles out.** `mcp:http:dev` passes `--idle-timeout-ms=0`, disabling the packaged daemon's 15-minute idle-shutdown default (`server/index.ts`'s own default, unaffected). Without this, a dev session idle past 15 minutes would silently close its own listener — the `SessionStart` hook only runs once per session, so nothing re-spawns it and the client loses its MCP tools with no error at all. Stop it explicitly with `pnpm mcp:http:stop` rather than relying on it to time out — and before removing a worktree, whose daemon would otherwise outlive the record it could be found by (`node .claude/scripts/cleanup-worktrees.mjs` runs that stop for every worktree it removes). That command acts on this checkout's data dir only: it signals the `with-dev-data-dir.mjs` wrapper recorded in `<data dir>/dev-wrapper.pid`, which forwards the stop to `tsx watch` and the daemon, then waits for the daemon to be gone. It signals no pid that fails the running rule below. Do not stop it by matching process names — the name is the same in every checkout and worktree, so it stops other lanes' daemons too.
>
> **A second daemon for the same data dir hands over to the first, and leaves it alone.** A second `pnpm mcp:http:dev` (or `pnpm dev`, or the `MCP_HTTP_DEBUG=1` recipe) beside the `SessionStart` hook's daemon finds that daemon running and exits 0 before starting `tsx watch`, with `` [with-dev-data-dir] reusing the dev daemon already running for <data dir> (pid N) — to run one in this terminal instead, `pnpm mcp:http:stop` first. `` So `pnpm dev` keeps Vite, and `pnpm mcp:debug:http` keeps Inspector. When the daemon running is a BUILT one (`pnpm mcp:http`, or `whiteboard daemon run` pointed at this data dir: every daemon running from `dist/` records `launch: "built"` in `daemon.json`), the hand-over says so instead — `` the BUILT daemon (pid N, running a build, not this checkout's source) is running for <data dir>; source edits will not reload it `` — still exiting 0; `pnpm mcp:http:stop` first to get the watch-mode daemon. "Running" is one rule, shared by this wrapper, `pnpm mcp:http:stop` and the `SessionStart` hook: the socket `<data dir>/daemon.json` names answers, or the pid it names is alive **and is the process that wrote the record** (`assessRecordedDaemon` in `dev-daemon-socket-lib.mjs`). On Linux the second half compares the process's start time (`/proc/<pid>/stat`) with the record's `startedAt`, so a record left by a daemon that died — whose pid an unrelated process has since taken, after a reboot or a pid wrap — reads as no daemon: the wrapper starts one, the hook starts one instead of waiting out its budget, and `pnpm mcp:http:stop` signals nothing and says why. A forward step of the wall clock (a guest VM's clock corrected after the host sleeps, say) makes a live daemon's start time read later than its record too, so before calling a late-starting pid stale, the rule asks the socket once for `/api/runtime/status` under the record's token, as `whiteboard daemon stop` does: a daemon naming the recorded pid is running and is stopped as usual. One answering as any other pid — or taking the connection and never answering, as a wedged daemon does — still holds the record: the wrapper hands over to it, the hook waits instead of starting a daemon that could not take the socket, and the stop refuses with exit 1 (so `cleanup-worktrees.mjs` keeps that worktree). Only a refused connection or a missing socket makes the record stale. Where there is no `/proc` (macOS, Windows) a live pid alone counts, so a stale record there still reads as running until you delete it. A daemon too busy to answer the ping still counts as running: the hook waits for it rather than starting a second, and the stop still reaches it. The running daemon keeps its record and `dev-wrapper.pid`, so the proxy, the native host and `pnpm mcp:http:stop` still find it. A daemon writes its record only once it listens, so that check alone cannot see one still booting. The wrapper therefore takes the same spawn lock as the `SessionStart` hook (below) from the check until the record appears or its child exits — the hook starts the wrapper as its direct child, so a lock held by the wrapper's parent counts as its own. A second start inside that boot window prints `another dev daemon is starting for <data dir> (pid N holds …/dev-daemon-spawn.lock); waiting for it to come up.`, then hands over exactly as above once the record appears (exit 0), or exits 1 if it is still starting after `WHITEBOARD_DEV_READY_TIMEOUT_MS` (default 30s). `dev-wrapper.pid` is created exclusively and removed only by the wrapper whose pid it holds, so a start beside a wrapper that is still running with no daemon up (one whose daemon crashed and is waiting under `tsx watch` for the next edit) exits 1 with `a dev wrapper (pid N) is already running for <data dir>` instead of starting a second watcher; a file left by a wrapper that no longer runs is replaced. `pnpm mcp:http:stop` stops such a wrapper on its own when no daemon is up, signals a BUILT daemon itself (no wrapper launches one), and when it times out names the pid that is still running.
>
> **The probe-decide-spawn sequence is mutually exclusive across processes.** Two `SessionStart` hooks starting close together (a new editor session plus a `new-worktree.mjs` run, say) used to both observe no daemon and both spawn `pnpm mcp:http:dev`, whose loser's daemon was refused on the socket — and worse, a window where nothing answered the socket, which an MCP client starting during that window would see as a connection failure for its entire session (clients connect once at startup and don't retry). `ensure-http-dev-daemon.mjs` now serialises the sequence:
>
> - **The lock.** It acquires an exclusive, atomically-created lock file (`<dataDir>/dev-daemon-spawn.lock`, so it is scoped per-worktree exactly like the socket) *before* its decisive check for a daemon, and holds it until the spawned daemon is confirmed reachable or the attempt definitively fails.
> - **A hook that loses the lock** does not exit or spawn a competitor. It polls for the daemon to become reachable (the same wait the winner does, bounded by `WHITEBOARD_DEV_READY_TIMEOUT_MS`) and exits 0 once it answers, since the developer's session needs a working daemon regardless of which process started it.
> - **A stale lock heals itself.** A lock left behind by a hook that crashed before releasing it is stolen once its recorded pid is no longer running, or once it exceeds `WHITEBOARD_DEV_SPAWN_LOCK_STALE_MS` (default 45s, deliberately longer than the ready-timeout default so a legitimately slow cold start is never mistaken for a crashed holder).
> - **The already-answering fast path** is unaffected — it still exits without ever touching the lock file.
>
> **Claude Code auto-wiring — usually a no-op today:** `node .claude/scripts/new-worktree.mjs <name>` calls `.claude/scripts/wire-worktree-mcp.mjs` as its last step, which fills the `whiteboard` slot with the **main checkout's** stdio proxy when the slot is empty. It never registers the worktree's own proxy: `~/.claude.json` keys a `--scope local` registration by the project the CLI resolves, and `claude mcp add` resolves every linked worktree of a repo to the same project — the main checkout's absolute path — so there is one `whiteboard` slot per repository, not one per worktree, and the main checkout is the one registration that outlives every worktree (a worktree's data dir is deleted with it). Following the day-to-day setup in [CONTRIBUTING.md](../../CONTRIBUTING.md) (register the `mcp-http-stdio-proxy.mjs` stdio proxy once, at `--scope local` under the name `whiteboard`, from the main checkout) fills that slot ahead of time, so in practice every worktree's wiring attempt finds it already taken and logs a skip instead of registering anything:
>
> ```
> [wire-worktree-mcp] skipping: claude mcp add --scope local resolves a linked worktree to the
> main checkout, which already registers "whiteboard". ~/.claude.json holds one project key per
> repository, so a per-worktree registration is not something the CLI can express. This worktree's
> daemon still runs on its own data dir — register `node <worktree>/packages/mcp-server/scripts/dev/mcp-http-stdio-proxy.mjs`
> under another name if you need it.
> ```
>
> The skip is a logged branch of the script, not a hardcoded no-op — a repo whose `whiteboard` slot is still empty would see the script add one, naming the main checkout's proxy. But once the main-checkout stdio-proxy registration from CONTRIBUTING.md is in place (the expected steady state), every subsequent worktree hits the skip above. Either way, the worktree's own dev daemon still starts on its own data dir regardless of Claude Code registration (see above); reach it through that worktree's proxy — the manual fallback `claude mcp add --scope local --transport stdio whiteboard -- node <worktree>/packages/mcp-server/scripts/dev/mcp-http-stdio-proxy.mjs` (swap `whiteboard` for a scratch name when the local-scope slot is already taken by the main checkout's proxy, which in steady state it is) — if you need that worktree's own isolated code and data rather than the main checkout's. The worktree setup step is non-fatal in every case: if wiring throws, exits nonzero, or hits the skip path, `new-worktree.mjs` logs it and still completes.
>
> - **Standalone use.** Run it against an existing worktree with `node .claude/scripts/wire-worktree-mcp.mjs <worktreePath>`, or repo-wide with `node .claude/scripts/wire-worktree-mcp.mjs --sweep` to remove `whiteboard` registrations left behind by worktrees that no longer exist. `--sweep` works whether it's run from the main checkout or from inside any linked worktree.
> - **What the sweep drops.** Because the CLI keys the registration by the main checkout, the sweep also drops the main checkout's own `whiteboard` entry once the worktree its `args` name no longer exists (an entry pointing at the main checkout or at a live worktree is kept). When the sweep empties the main checkout's slot it prints a re-register note with the exact `claude mcp add` command to run from the main checkout, because Claude Code then falls back to the published npm package without any error saying so.
> - **When it runs for you.** `cleanup-worktrees.mjs` runs the sweep after it removes worktrees; after a bare `git worktree remove`, run `--sweep` yourself.
> - **A slot naming a script that is gone.** When the main checkout's `whiteboard` registration names a proxy script that no longer exists — what a worktree removed without the sweep leaves behind — wiring does not log the skip above. It prints the two commands that repair the slot (`claude mcp remove whiteboard -s local`, then the `claude mcp add` for the main checkout's proxy) and runs neither, because both rewrite `~/.claude.json`. The `stale-issues.mjs` `SessionStart` hook prints the same note, under `--quiet` too, on every session start until the slot is repaired.
> - **Flags on these scripts.** Every script that parses its flags through `parseScriptArgs` (`.claude/scripts/script-flags.mjs`) answers `--help` with its usage and exits 0, and refuses an unknown flag with the usage and exit 2 rather than treating it as consent. `grep -rl parseScriptArgs .claude/scripts packages/mcp-server/scripts` lists them, among them the three scripts that spend API quota (`smoke/mcp-claude-cli-smoke.mjs`, `smoke/mcp-codex-cli-smoke.mjs` and `eval/mcp-tool-surface-eval.mjs`).
> - **Credentials.** The registration carries no token: the proxy reads `WHITEBOARD_TOKEN` from its own environment.
> - **Without the CLI.** If the `claude` CLI isn't on PATH yet, wiring is skipped with a different message instead of failing worktree setup; install `claude` and rerun `wire-worktree-mcp.mjs` (or follow CONTRIBUTING.md's stdio-proxy registration directly).

**Codex** — nothing to do: the repo-tracked `.codex/config.toml` already registers the dev stdio proxy as `whiteboard_dev` (and disables the plugin-provided published server).

**Claude Code** — register the stdio proxy once per repository (every worktree shares the main checkout's slot), per [CONTRIBUTING.md](../../CONTRIBUTING.md):

```bash
claude mcp add --scope local --transport stdio whiteboard -- \
  node "$(dirname "$(git rev-parse --path-format=absolute --git-common-dir)")/packages/mcp-server/scripts/dev/mcp-http-stdio-proxy.mjs"
```

The proxy survives daemon watch restarts and never loses the session-start connection race, which is why it is preferred over registering the HTTP URL directly (see AGENTS.md's "MCP Development Mode"). Reserve the published package's own `stdio` entrypoint for packaged-distribution checks and standalone entrypoint validation. See [mcp-debugging.md](./mcp-debugging.md) for the standard debugging workflow.

## Repo-local config auto-override

Opening this repo in Codex auto-overrides the published `npx` config with the local checkout; Claude Code does so once you have run the one-time registration above. Three configs participate:

| File | Launch target | Role |
|---|---|---|
| `.mcp.json` | `npx -y @kamiazya/whiteboard-mcp@latest` | Published `stdio` config. The Codex plugin (`./.codex-plugin/plugin.json`) references it via `"mcpServers": "./.mcp.json"`, and it is bundled into the release tarball. |
| `whiteboard` at `--scope local` in `~/.claude.json` | `node ./packages/mcp-server/scripts/dev/mcp-http-stdio-proxy.mjs` | Claude Code dev override, registered once per repository with the `claude mcp add --scope local` command above — every worktree resolves to the main checkout's slot. Local scope takes precedence over `.mcp.json`'s project scope. It is machine-private, so it is not tracked here. |
| `[mcp_servers.whiteboard_dev]` in `.codex/config.toml` | the same stdio proxy | Codex repo-layer dev override. The `_dev` suffix is load-bearing: `[mcp_servers.whiteboard]` in the same file is the published entry, pinned `enabled = false` so it does not compete. Codex merges layers `system < user < cwd < tree < repo < runtime`, with later layers winning. |

The Claude plugin (`.claude-plugin/plugin.json`) carries `mcpServers` inline. Keep it in sync with `.mcp.json`. The Codex plugin (`.codex-plugin/plugin.json`) uses `./`-relative paths. Update both manifests and the actual file layout together.

### Codex trust gating (first time)

Codex disables the cwd / tree / repo layers until the project is trusted. Either approve the prompt the first time you launch `codex` in the repo, or pre-trust:

```toml
# Add to ~/.codex/config.toml
[projects."/abs/path/to/whiteboard"]
trust_level = "trusted"
```

### Same-name server conflicts

- Claude Code: the `--scope local` registration should override `.mcp.json` (precedence: local > project). `.claude/settings.json` is not an option — its schema has no `mcpServers` field, and a definition placed there is silently ignored. Verify with `/mcp` if you change this.
- Codex: confirmed in source that `mcp_servers` is fully overwritten by later layers ([codex-rs/config/src/merge.rs](https://github.com/openai/codex/blob/main/codex-rs/config/src/merge.rs)).

If behavior diverges, fall back to renaming `.mcp.json` to `.mcp.json.published` and updating the Codex plugin path.

## When MCP server restart is required

`WHITEBOARD_ROOT` and `DIST_WEB_APP_DIR` in `packages/mcp-server/src/server/config.ts` resolve once at startup, relative to `import.meta.url`. After any of the following, restart the Claude Code session or run `/mcp reconnect`:

- Moving the source tree to a different path (e.g. into a different monorepo)
- Changing the `dist/web-app` build location
- Editing `config.ts` itself

This does not affect normal published usage through `npx -y @kamiazya/whiteboard-mcp@latest`, because each launch is a fresh spawn.

## The browser extension and its native host (ADR-0050)

The hosted app reaches the local daemon only through a browser extension; the
daemon listens on no loopback port (ADR-0050, closing-loopback stage done
2026-09-28). The web app in development reaches the dev daemon the same way,
through the development build of the extension, which also admits
`localhost`.

- `apps/extension` is a Manifest V3 extension that relays each page connection
  to one native messaging host process. `pnpm --filter @kamiazya/whiteboard-extension build`
  writes `dist/production` (admits the hosted app only) and `dist/development`
  (also `localhost` and `127.0.0.1`, for a dev server). Load either with
  **Load unpacked** on `chrome://extensions`; each manifest carries a key, so the
  production id is always `ckgipndlpblkhiplhnbbdnpnibflplje` and the
  development id `jmhladeopagobbneclpfligeahaheiml`. The two differ on purpose:
  a host installed for everyday use allows the production id alone, so a
  development build loaded into your own profile cannot hand the daemon to
  whatever serves a loopback port. The web app addresses the production id
  from the hosted app and the development id from any other page.
- The build also writes `dist/firefox-production` and `dist/firefox-development`.
  Firefox lets no page message an extension, so that build relays through a
  content script on the admitted pages instead, and its id is
  `whiteboard@kamiazya.github.io` (`whiteboard-dev@kamiazya.github.io` for the
  development build). Load it with **Load Temporary Add-on** on
  `about:debugging` (pick its `manifest.json`); it lasts until Firefox restarts.
- `whiteboard native-host install --json [--development] [--data-dir=<path>] [--manifest-dir=<path>] [--firefox-manifest-dir=<path>]`
  registers the host with each browser this user has run (Chrome, Chromium,
  Edge, Brave and Firefox, Ubuntu's snap Firefox included) on Linux and macOS,
  and on Windows with Chrome, Chromium, Edge and Firefox through a per-user
  registry key naming a manifest kept under the data dir (the daemon's socket
  there is a named pipe). It writes a launcher under the data dir and, per
  browser, a manifest that lets
  only the extension above start it — Chromium's naming the extension's origin,
  Firefox's its id, since Firefox refuses a manifest that carries both. The snap
  Firefox asks once, through a desktop dialog, before it first starts the host,
  and remembers the answer — a refusal too; the user guide says how to clear
  it. One host name
  means one data dir per browser: installing for `.dev-data` replaces the
  registration for `~/.whiteboard`. `--development` writes a manifest that
  allows the development build instead of the production one, and only into
  a directory named with `--manifest-dir`/`--firefox-manifest-dir` — a
  throwaway profile's, as `pnpm dev:connected` and the smokes use.
- The host relays only `/api/` requests, to the owner-only socket the daemon
  records in `daemon.json`, and attaches the daemon's token itself — the page
  never holds one.
- In the web app, **Connect through the extension** is offered wherever the
  app says no daemon is connected, once the extension answers: Settings >
  Connections, an empty browser workspace's first screen, and a browser-kept
  document's workspace popover. The daemon is
  remembered under the reserved address `https://daemon.whiteboard.invalid`,
  which nothing on a network answers: `createDaemonFetch` sends every request
  to that address through the extension, whatever fetch a caller passes, the
  session syncs over SSE (the bridge carries no WebSocket), and the SSE stream
  is the page's own rather than the SharedWorker's, since a worker cannot reach
  an extension. A later visit reconnects by pinging the daemon through the
  extension, with no pairing grant to renew.
- `pnpm --filter @kamiazya/whiteboard-extension smoke:bridge` proves the whole
  path in headless Chromium against a real daemon, including the built web app
  connecting, reading an agent's note, writing back, and seeing the agent's
  next edit arrive live. Branded Chrome ignores `--load-extension`, so it needs
  `pnpm --filter @kamiazya/whiteboard-extension exec playwright install chromium`
  once.
- `smoke:bridge:firefox` proves the same in Firefox, over WebDriver: Playwright
  cannot load an extension into Firefox. It needs geckodriver and a Firefox that
  is not the snap (whose portal dialog wants a person), named by `GECKODRIVER`
  and `FIREFOX_BIN` or found on `PATH`. Mozilla's own Linux tarball and a
  geckodriver release both work unpacked anywhere.

### Run the web app against the dev daemon

```bash
pnpm dev:connected              # a Chromium window
pnpm dev:connected --headless   # no window; attach over CDP instead
```

It ensures this checkout's dev daemon, builds the extension's development
build, registers the native host for this checkout's data dir (`.dev-data`, or
`WHITEBOARD_DATA_DIR`), starts `vite` for `apps/web`, and opens Playwright's
Chromium on the app with the extension loaded. In the app, **Connect through
the extension** reaches the daemon, so a document an agent creates through the
dev MCP proxy shows up in the workspace.

- The host is registered inside a throwaway Chromium profile
  (`<profile>/NativeMessagingHosts`), never in a browser of yours, so your
  own registration for `~/.whiteboard` is left alone. The profile is removed
  on exit (close the window, or Ctrl-C), and with it the connection: the next
  run asks to connect again. The dev daemon is shared and keeps running.
- It prints the app URL and a CDP endpoint (`--cdp-port=<n>` to pin it), which
  Playwright reaches with `chromium.connectOverCDP(<endpoint>)` and the
  Playwright MCP server with `--cdp-endpoint=<endpoint>` (next section).
- It starts its own `vite` on the first free port from `--port` (5173). A
  dev server already on 5173 may be another checkout's, so it is reused only
  when named with `--url=<url>`.
- Linux and macOS only: on Windows, Chromium finds a native host through a
  per-user registry key, which a throwaway profile cannot scope, and a
  development install writes no registry key, so the development build has no
  host to reach there.
- Not `WHITEBOARD_CHROME_PATH`: that is the test launcher's choice, usually
  branded Chrome or the headless shell, and neither loads an unpacked
  extension. `WHITEBOARD_DEV_CONNECTED_CHROME=<path>` names another Chromium.

### Give an agent session a browser (dogfooding)

The `dogfood-triage` workflow and the review workflow's optional dogfood pass
drive the app through the Playwright MCP server's browser tools. Nothing in this
repository registers that server, and a session cannot add one mid-run: an MCP
server's arguments are fixed when the client starts. So the browser is set up by
**you, before the session starts**, in this order:

1. Start the app on a pinned debugging port. Without `--cdp-port`, every run
   picks a new free port, and a registration made for the last one points at
   nothing:

   ```bash
   pnpm dev:connected --headless --cdp-port=9222
   ```

   If something already listens on that port (another checkout following this
   recipe, say), it stops at once and names the port. Pick another one and use
   it in step 2 as well.

2. **Your step:** register the Playwright MCP server against that port, for
   this checkout only. The agent does not do this, because it changes your
   client's configuration:

   ```bash
   claude mcp add --scope local playwright -- npx -y @playwright/mcp@0.0.83 --cdp-endpoint=http://127.0.0.1:9222
   ```

3. **Your step:** start a new session. Its browser tools now drive the
   Chromium that `dev:connected` opened, which is the one with the extension
   loaded.

Without these steps, the workflows stop and report a skip. They do not spend
agents on a browser the session does not have. Remove the registration with
`claude mcp remove --scope local playwright` when you are done.

#### Passkeys in the dogfooding browser

The offline read of a daemon workspace asks for a passkey: "Make readable
offline" in Settings > Connections creates one, and unlocking the copy while
the daemon is away asks for it again. Nobody can answer that prompt in a
headless browser, so `dev:connected --headless` gives every tab a virtual
passkey — one that confirms on its own, as a person's passkey provider does
after they confirm. `--virtual-passkey` turns it on with a window too, and
`--no-virtual-passkey` turns it off.

The virtual passkey has limits that a real one does not have, and each can
look like a product bug:

- **It lasts only for this `dev:connected` run.** A copy made readable
  offline during an earlier run cannot be unlocked. Turn it off and opt in
  again.
- **It is replaced when a CDP client attached to that tab disconnects.**
  Chromium removes a tab's virtual passkey whenever any CDP session on that
  tab detaches, including a session that never used WebAuthn.
  `dev:connected` notices within a second, puts a new one in place and
  prints `passkey: a CDP client detached from a tab…`. After that, new
  opt-ins work, but a copy opted in before it cannot be unlocked. A script
  that connects and disconnects for each step therefore loses the passkey
  between steps. A Playwright MCP server that stays connected for the
  session keeps it.
- **Only the frontmost tab answers.** With two tabs open, an opt-in in the
  background tab fails with "No passkey was confirmed, so nothing changed."
  Bring that tab to the front first (Playwright's `page.bringToFront()`).

## Cloudflare Pages header parity in local dev

`apps/web/public/_headers` (security headers, CSP) is only served by
Cloudflare Pages, so a policy mistake there used to be invisible until the
deployed origin broke (the missing `frame-src` shipped exactly this way).
Two layers close that gap:

- **Every `vite` dev/preview response** carries the `_headers` global block
  via `apps/web/vite-dev-headers.ts`. The one dev-only amendment is
  `script-src … 'unsafe-inline'` (the react-refresh preamble is inline);
  everything else — including what the CSP blocks — matches production. A
  CSP violation during normal dogfooding is therefore a real production
  bug, not dev noise.
- **Byte-exact Pages behavior** (path-scoped blocks, redirects):
  `pnpm --filter @kamiazya/whiteboard-web preview:pages` builds and serves
  `dist/` through `wrangler pages dev`.

## Test commands

```bash
pnpm dev             # Vite + the dev daemon together (both on .dev-data, this worktree's socket); with this checkout's dev daemon already running, its daemon half reuses it and exits 0 while Vite keeps running — only a half that FAILS ends the other
pnpm mcp             # the stdio MCP server only, from source (tsx), on .dev-data
pnpm build           # dist/server (apps/web's `build` ends with `copy-into-mcp-dist.mjs`, which copies dist/web-app in)
                     # the web build reads and writes OKF Markdown through the Rust core, so it fails until
                     # `pnpm --filter @kamiazya/whiteboard-core-wasm build:wasm` has staged the wasm
pnpm build:mcp       # the server alone: canvas-viewer's widget first, then `@kamiazya/whiteboard-mcp`'s build (a `pnpm --filter` build does not build its workspace dependencies, so the bare filter form fails on a clean checkout with "widget build output not found")
pnpm test            # optional: every Vitest project at once; CI runs the matrix
pnpm typecheck       # tsc --noEmit
pnpm smoke           # MCP smoke
pnpm smoke:e2e       # stdio MCP subprocess: every tool in COVERED_TOOLS, wb_workspace_edit -> wb_canvas_edit -> version save/list/restore -> document.set -> wb_document_get
pnpm smoke:claude    # Claude subprocess smoke (uses API quota)
pnpm smoke:codex     # Codex subprocess smoke (uses API quota)
pnpm eval:tool-surface # LLM-driven tool-surface eval on a seeded fixture (uses API quota; ADR-0031)
```

`packages/canvas-viewer`'s self-contained widget bundle (`dist/widget/canvas-viewer.html` — all JS/CSS/fonts inlined, zero external requests) is regenerated with:

```bash
pnpm --filter @kamiazya/whiteboard-canvas-viewer build:widget
```

Default local pass after a change. CI runs every suite a pull request reaches (the full matrix on main), so a local full run is the same work twice; run the area you touched, then the gates:

```bash
pnpm test:affected           # the vitest projects CI would select for your change against origin/main (working tree included); --list prints them without running
pnpm test --project <area>   # the nearest project(s) for what you touched; CONTRIBUTING.md's table names them
pnpm typecheck               # tsc --noEmit in every workspace package that defines a typecheck script (mcp-server also checks its test files, which its build config excludes: tsconfig.test.json)
pnpm smoke:e2e               # stdio MCP subprocess: wb_workspace_edit -> wb_canvas_edit -> version save/list/restore -> document.set -> wb_document_get
pnpm check:local             # every gate CI's check job runs
pnpm test:browser            # when the change touches real-browser behavior
pnpm test                    # optional: every project at once, not required; full suite (see vitest.projects.json): mcp-node, mcp-smoke, daemon-client node, model node, ports node, facet-engine node, facet-ui jsdom, plugin-visual node/jsdom, codec node/rust, loro-adapter node, search node, core-wasm node/rust, reference-graph node, server-core node, workspace-index node, history node, scene node, extension node, arch-lint-node, canvas-render node/browser/rust, web-rust, canvas-viewer node/jsdom/browser, apps/web node/jsdom/browser/browser-window-state (Playwright projects are slower; the rust projects need the wasm artifact: `pnpm rust:build:wasm`, then `pnpm --filter @kamiazya/whiteboard-core-wasm stage:wasm`; `web-rust` also needs `pnpm rust:build:wasm:oracle`)
```

### What a pull request runs

On a pull request, CI runs only the tests and jobs the change reaches. `tools/checks/src/affected.mjs` maps each changed file to the workspace package that owns it, adds every package that depends on one of those (dev dependencies included), and selects their vitest projects and the CI jobs that exercise them; `arch-lint-node` runs on every change, because its guards read every package. A job the change does not reach still reports: it runs a **Not affected by this change** step that says why, and `ci-gate` accepts that only when the run's `scope` job agrees.

The selection fails closed. A change to a root build, install or test config (the lockfile, `package.json`, the vitest, tsconfig and biome configs, `.node-version`), to `ci.yml` or its actions, to `tools/checks`, the lint plugins or `patches/`, or to any path no rule attributes, runs everything. So does every push to `main` and every merge-queue run. Changes under `docs/`, `.claude/`, `skills/`, `tests/`, the other `.github/` files and root documents such as `README.md` run the packages whose source names that path.

`pnpm test:affected` runs the same selection locally against `origin/main` (`--base <ref>` for another base). It leaves `mcp-smoke` to CI, since that project needs a widget build first. To see what the selection would have saved over recent history, run `node tools/checks/src/affected-replay.mjs --count 50`, which replays it over `main`'s merged pull requests and prices each run with job timings measured from real CI runs (`affected-replay.mjs profile` re-measures them).

For a fast, narrow pass while iterating on `packages/mcp-server` (selects only the `mcp-node` project out of the thirty-two configured in `vitest.projects.json`; the table in [CONTRIBUTING.md](../../CONTRIBUTING.md) lists what each project covers, so everything it does not cover is not run):

```bash
pnpm test --project mcp-node
```

If you also need a zero-context LLM-level check:

```bash
pnpm smoke:claude   # spawn the claude CLI; verifies tools are callable via description / schema (uses API quota)
pnpm smoke:all      # smoke:e2e + smoke:claude (spends API quota)
```

The project-scoped skill `.claude/skills/whiteboard-mcp-smoke/SKILL.md` encodes this workflow — restart triage, which smoke to run in what order, and how to read a failure — so a "verify behavior" request can trigger it without restarting manually.

## Shared-channel hygiene

Three rules for anything that spawns a child process, writes to a shared stream, or reads ambient configuration — release scripts, smoke harnesses, `tools/checks/*`, and CI workflow steps alike:

- **Pass child-process env explicitly, never rely on ambient job/step env.** A GitHub Actions job-level `env:` is inherited by every step in that job, not just the one that needs it — this silently widens the blast radius of a variable like `WHITEBOARD_DEV` (which switches the daemon spawn between `tsx`-from-source and the built `dist/`) to steps that never asked for it. Scope environment variables to the step (or the specific subprocess call) that actually consumes them.
- **stdout is a data channel, not a log.** Anything that pipes a subprocess's stdout for parsing (`npm pack --dry-run --json`, MCP stdio framing, etc.) breaks the moment unrelated diagnostic output lands on the same stream. Server code logs through `getLogger` (stderr); CLI scripts that produce a machine-readable result write diagnostics to stderr and reserve stdout for the result.
- **Configuration is read at the point of use, not frozen into a module constant at import time.** A constant computed once from `process.env` at module load survives past the point where the surrounding process legitimately changes that environment (e.g. a test stubbing it, or a long-lived watch process), and the drift is invisible until something depends on the frozen value. Read `process.env` (or an injected equivalent) where the decision is actually made.
