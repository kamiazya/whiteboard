# MCP Debugging

This repo uses the official MCP Inspector as the default debugging tool for MCP work.

`AGENTS.md` is the short agent-facing workflow summary. This document is the human-facing debugging reference with the concrete MCP commands, protocol expectations, and verification steps.

References:

- MCP Inspector: `https://modelcontextprotocol.io/docs/tools/inspector` (`pnpm mcp:inspect` runs a version pinned in `packages/mcp-server/package.json`, fetched by `npx`; bump the pin on purpose, not by whatever is newest)
- MCP Debugging Guide: `https://modelcontextprotocol.io/docs/tools/debugging`

## Protocol Support

This repo runs the MCP TypeScript SDK **v2 packages** (`@modelcontextprotocol/server` / `client`) and serves **both protocol eras** on every transport:

- **2026-07-28 (modern)**: each request is self-contained (no `initialize` handshake, no `Mcp-Session-Id`; `_meta` carries `protocolVersion`/`clientCapabilities`). On HTTP `/mcp` this is served by `createMcpHandler` (per-request factory, `legacy: 'reject'`); the route classifies eras with `isLegacyRequest` — the exact predicate the handler itself uses. On stdio, `serveStdio` pins the connection's era at the opening exchange.
- **2025-era (legacy)**: served by the pre-existing hand-wired stateless path (fresh per-request `WebStandardStreamableHTTPServerTransport` with `enableJsonResponse: true`) so legacy clients' response framing (plain JSON bodies) is byte-compatible with what the stdio proxy and the web app expect. Legacy `initialize` negotiation is unchanged:
  - a supported protocol version is echoed back;
  - an unsupported version falls back to the SDK latest legacy version.

Legacy versions accepted by the SDK's `initialize` negotiation:

- `2025-11-25` (SDK latest legacy fallback)
- `2025-06-18`
- `2025-03-26`
- `2024-11-05`
- `2024-10-07`

Note on the deprecated core Logging capability (`logging/setLevel` + `notifications/message`): a record is forwarded only to the request that emitted it — the tool call's own `ctx.mcpReq.log` — so a client never receives records from another request or from work that belongs to no request (background workers, routes, sync streams). What reaches a client follows from that:

| transport | era | what a client receives |
|---|---|---|
| stdio | 2025 | records from its own tool calls; `logging/setLevel` holds for the connection |
| stdio | 2026-07-28 | records from a tool call whose `_meta` sets `io.modelcontextprotocol/logLevel` (the threshold) |
| HTTP `/mcp` | 2025 | nothing: the endpoint answers in JSON mode, which has no stream for a request's notifications. `logging/setLevel` is accepted and has no effect |
| HTTP `/mcp` | 2026-07-28 | records from a tool call whose `_meta` sets `io.modelcontextprotocol/logLevel`, on that call's response stream |
| HTTP `/mcp` on server mode | any | nothing. The caller is a member of a shared server, not its operator, and a record can carry an error's stack, a storage path or another user's ids — the same detail a failed tool call's text withholds from them. The operator reads the server's stderr |

The development stdio proxy (`mcp-http-stdio-proxy.mjs`, below) is not a transport of its own: it relays each stdin line to HTTP `/mcp`, so a client on it gets the HTTP rows. A client that negotiates (`versionNegotiation: { mode: 'auto' }`, or a `2026-07-28` pin) runs the modern era through it and receives a `_meta`-opted call's records ahead of the result; a client that never negotiates runs the 2025 era and receives none. `mcp-http-stdio-proxy.script.test.ts` pins both against a real daemon.

`WHITEBOARD_LOG_LEVEL` applies first: a record below it is never produced. Structured logs always reach stderr regardless, and stderr is where to look for anything outside a tool call. `logging-forwarding.test.ts` pins each row, and `logging-forwarding.server-mode.test.ts` the server-mode one.

When upgrading the `@modelcontextprotocol/*` packages, re-check this matrix, the era tests (`app.test.ts` modern-pinned client, `serve-stdio-eras.test.ts`), and the related initialize tests before shipping.

## Recommended Flow

1. Start the dev daemon in watch mode (`pnpm mcp:http:dev`).
2. Open Inspector on the development stdio proxy (`pnpm mcp:inspect`), which reaches the daemon's `/mcp` over its socket.
3. Verify `initialize` and `tools/list` first.
4. Reproduce the target tool call in Inspector before debugging inside Codex or Claude Code.
5. If the problem only appears in a real client, compare:
   - Inspector result
   - client logs
   - `/mcp` debug logs with `MCP_HTTP_DEBUG=1`

## Commands

From the repo root:

```bash
pnpm mcp:http:dev
pnpm mcp:inspect
pnpm mcp:inspect:stdio
pnpm mcp:debug:http
```

What each does:

- `pnpm mcp:http:dev`: starts the local daemon in watch mode; it serves `/mcp` on its owner-only socket (a named pipe on Windows) and listens on no TCP port (ADR-0050)
- Claude Code / Codex sessions reach that endpoint through the stdio proxy `packages/mcp-server/scripts/dev/mcp-http-stdio-proxy.mjs` (spawned per session; ensures the daemon, waits for readiness, retries per request across watch restarts). Both protocol eras traverse it: it derives a modern request's `MCP-Protocol-Version` / `Mcp-Method` / `Mcp-Name` headers from the line, and relays every message of a streamed reply in order. What does not traverse is anything the daemon sends outside a request's reply (tools `listChanged`), so reload the client to pick up a changed tool list. It forwards over the owner-only socket the daemon names in `<dataDir>/daemon.json` (`socketPath`, ADR-0050 decision 2): while there is no record — the daemon is starting, or between the halves of a watch restart — a request waits within the retry budget for one to appear. A client on that socket still sends the bearer token, since the socket serves the same app with the same checks — `curl --unix-socket <path> http://localhost/mcp …`. Claude Code reads the proxy from a LOCAL-scope registration (`claude mcp add --scope local … mcp-http-stdio-proxy.mjs`, once per repository — every worktree shares the main checkout's slot), which shadows `.mcp.json`'s published `npx` definition; `settings.json` has no `mcpServers` field, so never define servers there. Inspector goes through the same proxy.
- `pnpm mcp:inspect`: starts the official MCP Inspector UI on the same stdio proxy, so it reaches this checkout's dev daemon over its socket (starting one if none answers). Inspector has no Unix-socket transport of its own.
- `pnpm mcp:inspect:stdio`: starts Inspector against the stdio MCP server run from SOURCE, on this checkout's `.dev-data` (`run-source-stdio.mjs`) — not the packaged entry
- `pnpm mcp:debug:http`: runs `mcp:http:dev` and Inspector together for quick iteration. With this checkout's dev daemon already running (the `SessionStart` hook's, say), the daemon half reuses it and exits 0 — `reusing the dev daemon already running for <data dir> (pid N)` — and Inspector reaches that daemon. A running BUILT daemon (`pnpm mcp:http`) is handed over to the same way but named as one — `the BUILT daemon (pid N, …) … source edits will not reload it`; `pnpm mcp:http:stop` first to watch a daemon's output in this terminal

## First-Pass HTTP Debug Loop

1. Start the daemon:

```bash
pnpm mcp:http:dev
```

2. In another terminal, open Inspector. It launches the stdio proxy itself, so there is no URL to enter:

```bash
pnpm mcp:inspect
```

3. Run these calls in order:
   - `initialize`
   - `tools/list`
   - the failing `tools/call`

4. Only compare against Codex or Claude Code after Inspector reproduces or disproves the problem.

## When To Use HTTP vs STDIO

- Prefer HTTP (`/mcp`) for active development. The stdio proxy the client launches retries across daemon restarts, so a code change restarts the daemon without reconnecting the client; the daemon listens on an owner-only socket, not a TCP port.
- Use stdio Inspector (`pnpm mcp:inspect:stdio`) only when debugging stdio-specific startup issues. It runs the stdio server from source; the packaged entry is the built CLI's `mcp` command, run after `pnpm build` on a data dir of its own: `WHITEBOARD_DATA_DIR="$(mktemp -d)" node packages/mcp-server/dist/cli/index.js mcp` (or the checkout's `.dev-data`). Without `WHITEBOARD_DATA_DIR` it opens `~/.whiteboard`, the installed release's store, and a checkout build may carry migrations no release ships yet: once it migrates that store, the installed release refuses to start on it.

## Enable Request Logging

Set `MCP_HTTP_DEBUG=1` before starting the HTTP daemon. The `SessionStart` hook has usually started one already without it, and a second start on the same data dir reuses the running one and exits 0 rather than replacing it, so stop the running one first:

```bash
pnpm mcp:http:stop
MCP_HTTP_DEBUG=1 pnpm mcp:http:dev
```

This logs:

- `initialize` payload summary, including advertised client capabilities
- per-request timing for `/mcp`
- JSON-RPC method name
- request id
- HTTP status

Log format: the daemon logger writes one JSON line per record to `stderr` (never stdout, which carries the stdio frames), with `"scope":"mcp-http"`. The `msg` field says which event it is:

- `mcp-http:init` — the `initialize` payload summary
- `mcp-http` — the per-request line (`httpMethod`, `path`, `jsonrpcMethod`, `requestId`, `status`, `durationMs`)
- `mcp-http:construct` / `mcp-http:destruct` (and `-skipped` / `-error`) — per-request server lifecycle timing

`MCP_HTTP_DEBUG=1` lowers `WHITEBOARD_LOG_LEVEL` to `info` so these records survive the default `warning` gate; filter them with, for example, `jq 'select(.scope == "mcp-http")'`.

## Debug Checklist

### 1. Transport sanity

- Does the daemon answer on its socket, the way the proxy and the hooks reach it? From the checkout root:
  `curl --unix-socket "$(node -p "require('./.dev-data/daemon.json').socketPath")" http://localhost/api/runtime/ping` should return `200`. No `daemon.json` means no daemon is running for this checkout's data dir.
- Does Inspector (`pnpm mcp:inspect`) connect through the proxy?
- Does `tools/list` succeed?

### 2. Capability negotiation

- Inspect the `initialize` exchange
- Confirm which `protocolVersion` the client asked for and which version the server returned
- Confirm the client actually advertises the capabilities your server expects
- Treat capability mismatch as a first-class cause of `-32602` and related integration failures

### 3. Tool contract

- Reproduce the failing call in Inspector
- Compare the tool input schema shown by Inspector with what the client actually sends
- Check whether the issue reproduces in Inspector before blaming the client

### 4. Runtime-specific issues

- If Inspector works but the client fails, inspect the client logs and UI developer tools
- For Claude-family clients, check MCP/client logs and browser-style DevTools where available

### 5. Regression

- After manual verification, preserve the scenario in `mcp-node`, `web-browser`, or E2E as appropriate

## Database Migration Errors

If the daemon fails to start because the database's migration history does not
match the build, the message says which of three situations it is, and the
remedies differ. Both messages name the database path the daemon actually
opened: the file under the data directory, or the one `WHITEBOARD_DATABASE_URL`
points at (credentials removed), never an assumed `~/.whiteboard`.

- **The database was written before the schema reset.** Before 1.0 the
  daemon's forty-seven migrations were folded into one baseline,
  `0001-baseline`, equal to the current schema, and nothing upgrades a
  database from the old history. A database whose log names any of those
  steps (`RETIRED_MIGRATION_NAMES` in `published-migration-names.ts`) is
  refused with `IncompatibleDatabaseError` before anything runs on it, and the
  message carries the way across. To keep its documents: start the earlier
  release on that data directory and save each document from the web app
  (**More actions → Export… → Save as Markdown** for a note, **Save as JSON
  Canvas** for a canvas); start this release on a fresh data directory (an
  empty `WHITEBOARD_DATA_DIR`, or the old one moved aside); then bring the
  files in with **New → Import file…**
  ([export and import a document](../how-to-guides/export-and-import-a-document.md)).
  Versions, comments and uploaded images do not travel in those files. With
  nothing to keep, move the data directory aside and restart. A backup taken
  by the earlier release (`whiteboard server backup`) restores the old
  database and is refused the same way, so it is not a way across. The same
  refusal, with the same message, answers a data directory still in a layout
  an earlier release wrote — a flat `blobs/` or `<workspaceId>/files/` at its
  top (from before tenants), or the retired `trusted-web-origins.json` /
  `.lock` — found before the database is opened, so nothing in it is moved,
  removed or created.
- **The database was migrated by a newer release.** It recorded a migration
  after the last one this build publishes, so this build is the older side.
  Upgrade `@kamiazya/whiteboard-mcp` (or rebuild a current checkout) and keep
  the database. The message never advises deleting it: nothing is wrong with
  the data.
- **A migration the database recorded no longer exists.** Its name is inside
  the range this build publishes, usually because it was renamed. Renumbering
  one does that to every database that already ran it, which the pre-1.0
  policy below permits; `published-migration-names.ts` is what makes such a
  rename land in a diff a reviewer sees rather than silently. Re-create the
  database, as below.

A third failure is neither, and must not be answered by re-creating anything:
a plain schema error at some migration step on a data directory that was fresh
or had a migration pending — `table "…" already exists`, `no such table`,
`no such column`, `duplicate column`, or
`UNIQUE constraint failed: kysely_migration.name`. That was two processes
migrating the same data directory at once (two stdio servers, `pnpm mcp` twice,
`pnpm mcp:http:dev` beside `pnpm mcp`), and the loser died at whichever step it
collided on. Startup now serializes them on `migration.lock` in the data
directory: the second process logs `waiting for another process to finish
migrating this data directory` (at `warning`, the default level, naming the
holder's pid, the lock file and the deadline) and then finds nothing pending. A
lock left by a process that exited, or whose pid a later process has taken, is
replaced; a live holder — or one recorded on another host, such as a container
sharing the data volume, whose pid means nothing here — is waited out for 120
seconds, after which the error names it and the lock file. On a build older than the lock, **restart the
failed process** — the winner's database is intact. Do not delete `.dev-data`:
it holds this checkout's ticket documents.

**Pre-1.0 policy**: the data dir's databases are **disposable**. For a renamed or missing migration, re-create the database; for one written before the schema reset, export what you want to keep first (above). `pnpm mcp:http:dev` defaults to the repo-local `.dev-data/` dir (see [development.md](./development.md)) rather than the packaged install's `~/.whiteboard` — adjust the path below if you set `WHITEBOARD_DATA_DIR` yourself:

```bash
# 1. Stop any running daemon first
# 2. Back up anything you want to keep. The copy goes under tmp/, which git
#    ignores: it holds daemon.json (the dev token) and the macaroon root key
cp -r .dev-data tmp/dev-data.bak

# 3. Remove the database
rm .dev-data/whiteboard.db

# 4. Restart the daemon — it will create a fresh database
pnpm mcp:http:dev
```

The daemon should print `READY` after re-creating the schema from scratch.

A fresh `WHITEBOARD_DATA_DIR` always works as a quick sanity check:

```bash
WHITEBOARD_DATA_DIR=/tmp/wb-test WHITEBOARD_DEV=1 pnpm mcp:http:dev
```

## MCP Tools Not Visible After Starting Daemon

If you start the daemon **after** opening a Claude Code (or Codex) session, the whiteboard
MCP tools will not appear in that session. MCP connections are established at session start;
a daemon launched mid-session is not picked up automatically.

**Fix:** start the daemon first, then start or restart the Claude Code session.

```bash
# 1. Start the daemon
pnpm mcp:http:dev

# 2. Open a new Claude Code session (or run /mcp reconnect if your client supports it)
```

The repo-local `SessionStart` hook (`packages/mcp-server/scripts/dev/ensure-http-dev-daemon.mjs`)
pings `/api/runtime/ping` over the socket named in this checkout's daemon record, and auto-spawns
the daemon when nothing answers as a session opens, so in normal use this situation should not arise. If the hook is disabled
or the project is not yet trusted, start the daemon manually before opening the session.

If MCP tools go missing mid-session with no error, check whether the daemon is still answering on
its socket (the `curl --unix-socket` line in the checklist above) before assuming a client bug — `mcp:http:dev` passes
`--idle-timeout-ms=0` specifically so the dev daemon never self-terminates on idle, but a daemon
started without that flag (a stale build, a hand-run `pnpm --filter @kamiazya/whiteboard-mcp exec
node dist/server/daemon-entry.js`, or `whiteboard daemon run`) still inherits the packaged 15-minute idle-shutdown default and
can vanish silently, since the `SessionStart` hook only fires once per session and never re-spawns
mid-session. A second daemon started for the same data dir finds the socket answering and exits
with `another daemon is already listening on this socket` rather than taking it over.

If the hook itself times out waiting for the spawned daemon to answer the ping on its socket, it
prints `MCP tools will be unavailable for this session` and exits non-zero — the session
starts anyway, just without whiteboard MCP tools; check `tmp/logs/mcp-http-dev.log` for what the
daemon was doing, then start it manually (`pnpm mcp:http:dev`) and reconnect. The wait bound
defaults to 30s (cold `tsx` + `happy-dom` + canvas + resvg startup) and is overridable via
`WHITEBOARD_DEV_READY_TIMEOUT_MS` (milliseconds; a non-numeric, non-integer, zero, or negative
value falls back to the 30s default) — mainly useful for shortening the wait when scripting or
testing the hook itself, not something a normal dev session needs to set.
