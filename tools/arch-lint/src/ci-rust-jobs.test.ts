// ci.yml's Rust jobs and rust-fuzz-nightly.yml, held to the scripts and
// crates they run. Each fact here is written twice — once where a tool or a
// gate is defined, once in the workflow — and nothing else notices when the
// copies part:
//
//   - a tool version the workflow installs that the script then refuses
//     ("cargo-deny 0.20.2 is required, found 0.21.0") fails the job, but a
//     version bumped in the script and not in the workflow fails only in CI,
//     after the push;
//   - a gate step dropped from the `rust` job leaves it green having checked
//     less, which reads exactly like a pass;
//   - RUSTFLAGS anywhere in the job's environment REPLACES every other source
//     of rustflags, so the size ledger and the reproducibility check would
//     measure a build that does not ship;
//   - actions/cache keys an entry by its path list too, so a PR job restoring
//     the nightly corpus under a different list restores nothing, silently.

import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { describe, expect, it } from 'vitest'
import { parse as parseYaml } from 'yaml'
import { REPO_ROOT } from './scan-roots.js'

interface Step {
  name?: string
  uses?: string
  run?: string
  if?: string
  env?: Record<string, unknown>
  with?: Record<string, unknown>
}
interface Job {
  name?: string
  needs?: string | string[]
  if?: string
  env?: Record<string, unknown>
  steps?: Step[]
  strategy?: { 'fail-fast'?: boolean; matrix?: Record<string, unknown> }
}
interface Workflow {
  env?: Record<string, unknown>
  jobs: Record<string, Job>
}

const read = (path: string): string => readFileSync(join(REPO_ROOT, path), 'utf-8')
const ci = parseYaml(read('.github/workflows/ci.yml')) as Workflow
const release = parseYaml(read('.github/workflows/release.yml')) as Workflow
const previewPr = parseYaml(read('.github/workflows/preview-pr-build.yml')) as Workflow
const previewLatest = parseYaml(read('.github/workflows/deploy-preview.yml')) as Workflow
const nightly = parseYaml(read('.github/workflows/rust-fuzz-nightly.yml')) as Workflow
const mutation = parseYaml(read('.github/workflows/mutation.yml')) as Workflow
const sonarqube = parseYaml(read('.github/workflows/sonarqube.yml')) as Workflow

// Loaded by URL as rust-mutants-ledger.test.ts loads it: tools/checks is a
// workspace of its own, and a relative import across it is an escape.
const { IN_DIFF_EVENTS } = (await import(
  pathToFileURL(join(REPO_ROOT, 'tools/checks/src/rust-mutants-ledger.mjs')).href
)) as { IN_DIFF_EVENTS: string[] }

const RUST_JOBS = ['rust', 'rust-cross-target', 'rust-fuzz-pr', 'rust-mutants']
const stepsOf = (workflow: Workflow, id: string): Step[] => workflow.jobs[id]?.steps ?? []
const runs = (workflow: Workflow, id: string): string[] =>
  stepsOf(workflow, id).flatMap((step) => (step.run === undefined ? [] : [step.run]))

/** The version a source file pins, read by a pattern that must match once. */
function pinned(path: string, pattern: RegExp): string {
  const match = read(path).match(pattern)
  if (match?.[1] === undefined) throw new Error(`${path} no longer matches ${pattern}`)
  return match[1]
}

/** Each tool the Rust jobs install, and where the code that refuses a wrong one pins it. */
const TOOL_PINS: Record<string, string> = {
  'cargo-deny': pinned('tools/checks/src/rust-check.mjs', /cargo-deny --version (\S+?)'/),
  'wasm-bindgen': pinned('Cargo.toml', /^wasm-bindgen = "=([^"]+)"/m),
  'cargo-auditable': pinned('crates/xtask/src/dist.rs', /cargo-auditable --version (\S+?)"/),
  'cargo-about': pinned('crates/xtask/src/notices.rs', /const ABOUT_VERSION: &str = "([^"]+)"/),
  'cargo-llvm-cov': pinned(
    'crates/xtask/src/coverage.rs',
    /const LLVM_COV_VERSION: &str = "([^"]+)"/,
  ),
}
const FUZZ_PIN = pinned('tools/checks/src/rust-fuzz.mjs', /cargo-fuzz --version (\S+?)'/)
const MUTANTS_PIN = pinned('tools/checks/src/rust-mutants.mjs', /const VERSION = '([^']+)'/)

describe('the rust job runs every Rust gate', () => {
  it.each([
    'pnpm rust:check',
    'pnpm rust:build:wasm',
    'pnpm rust:build:wasm:oracle',
    'pnpm exec vitest run --project=canvas-render-rust',
    'pnpm --filter @kamiazya/whiteboard-core-wasm stage:wasm',
    'pnpm --filter @kamiazya/whiteboard-core-wasm typecheck:abi',
    'pnpm exec vitest run --project=core-wasm-rust',
    'pnpm rust:release:check',
  ])('runs %s, gated on its own scope', (command) => {
    const step = stepsOf(ci, 'rust').find((s) => s.run?.trim() === command)
    expect(step, `no step of the rust job runs \`${command}\``).toBeDefined()
    expect(step?.if).toBe("steps.scope.outputs.run == 'true'")
  })

  it('stages the shipped wasm before any vitest project that loads it', () => {
    // canvas-render-rust reaches the SHIPPED core through
    // `test-utils/node-core`, which reads the staged artifact, as well as the
    // oracle; staged after it, nine of its files failed on CI with the
    // artifact missing while a machine holding both passed.
    const commands = stepsOf(ci, 'rust').map((s) => s.run?.trim())
    const at = (command: string) => commands.indexOf(command)
    const stage = at('pnpm --filter @kamiazya/whiteboard-core-wasm stage:wasm')
    expect(stage).toBeGreaterThan(at('pnpm rust:build:wasm'))
    for (const project of ['canvas-render-rust', 'core-wasm-rust']) {
      expect(stage, project).toBeLessThan(at(`pnpm exec vitest run --project=${project}`))
    }
  })

  it('leaves the wasm32 cross-target tests to their own job, so they never run twice', () => {
    // rust:check is what the rust job runs, so a cross-target step there
    // would double the slowest Rust gate rather than parallelise it.
    expect(read('tools/checks/src/rust-check.mjs')).not.toMatch(/'cross-target'/)
    expect(runs(ci, 'rust').join('\n')).not.toMatch(/cross-target/)
  })

  it('runs the PR fuzz script on a pull request and every target on any other event', () => {
    const script = runs(ci, 'rust-fuzz-pr').join('\n')
    expect(script).toMatch(/^\s*pnpm rust:fuzz:pr\s*$/m)
    expect(script).toMatch(/^\s*pnpm rust:fuzz:pr --all\s*$/m)
    const step = stepsOf(ci, 'rust-fuzz-pr').find((s) => s.run?.includes('rust:fuzz:pr'))
    // The merge commit's first parent: what the change is diffed against.
    expect(step?.env?.RUST_FUZZ_BASE).toBe('HEAD^1')
  })
})

describe('the rust-cross-target job runs the wasm32 cross-target tests', () => {
  const steps = stepsOf(ci, 'rust-cross-target')

  it.each(['cargo xtask cross-target'])('runs %s, gated on its own scope', (command) => {
    const step = steps.find((s) => s.run?.trim() === command)
    expect(step, `no step of the rust-cross-target job runs \`${command}\``).toBeDefined()
    expect(step?.if).toBe("steps.scope.outputs.run == 'true'")
  })

  it('is the command pnpm rust:cross-target names, so the local pass runs the same gate', () => {
    const scripts = (JSON.parse(read('package.json')) as { scripts: Record<string, string> })
      .scripts
    expect(scripts['rust:cross-target']).toBe('cargo xtask cross-target')
  })

  it('computes its own scope, the rust scope, and is in ci-gate', () => {
    const scope = steps.find((s) => s.name === 'Detect change scope')
    expect(scope?.run).toBe(
      'node tools/checks/src/affected-cli.mjs job rust-cross-target --event "$EVENT"',
    )
    expect(ci.jobs['ci-gate']?.needs).toContain('rust-cross-target')
  })

  it('saves its cache from main only, as the rust job does', () => {
    const cache = (id: string) =>
      stepsOf(ci, id).find((s) => s.uses?.startsWith('Swatinem/rust-cache@'))
    expect(cache('rust-cross-target')?.with?.['save-if']).toBe(cache('rust')?.with?.['save-if'])
    expect(cache('rust-cross-target')?.uses).toBe(cache('rust')?.uses)
  })
})

describe('the Rust jobs install the tool versions the scripts require', () => {
  const installs = stepsOf(ci, 'rust').filter((s) => s.uses?.startsWith('taiki-e/install-action@'))
  const tools = Object.fromEntries(
    installs
      .flatMap((s) => String(s.with?.tool ?? '').split(','))
      .map((spec) => spec.trim().split('@') as [string, string]),
  )

  it('installs through one pinned step that may not fall back to another source', () => {
    expect(installs).toHaveLength(1)
    expect(installs[0]?.with?.fallback).toBe('none')
  })

  it.each(Object.entries(TOOL_PINS))('installs %s at %s', (tool, version) => {
    expect(tools[tool], `the rust job installs ${tool} at another version`).toBe(version)
  })

  it('installs no tool the scripts do not pin', () => {
    expect(Object.keys(tools).sort()).toEqual(Object.keys(TOOL_PINS).sort())
  })

  it.each([
    ['ci.yml rust-fuzz-pr', runs(ci, 'rust-fuzz-pr')],
    ['rust-fuzz-nightly.yml fuzz', runs(nightly, 'fuzz')],
  ])('%s installs cargo-fuzz at the version rust-fuzz.mjs names', (_where, scripts) => {
    const versions = [...scripts.join('\n').matchAll(/cargo-fuzz --version (\S+)/g)].map(
      (m) => m[1],
    )
    expect(versions.length).toBeGreaterThan(0)
    expect(new Set(versions)).toEqual(new Set([FUZZ_PIN]))
  })

  it('has rust-cross-target install only the wasm32 test runner, at the pin, through one step', () => {
    const own = stepsOf(ci, 'rust-cross-target').filter((s) =>
      s.uses?.startsWith('taiki-e/install-action@'),
    )
    expect(own).toHaveLength(1)
    expect(own[0]?.with?.fallback).toBe('none')
    expect(own[0]?.uses).toBe(installs[0]?.uses)
    expect(own[0]?.with?.tool).toBe(`wasm-bindgen@${TOOL_PINS['wasm-bindgen']}`)
  })
})

describe('the rust-mutants job runs the pinned cargo-mutants after a green baseline', () => {
  const steps = stepsOf(ci, 'rust-mutants')

  it('installs and caches the version rust-mutants.mjs requires', () => {
    const installs = [
      ...runs(ci, 'rust-mutants')
        .join('\n')
        .matchAll(/cargo-mutants --version (\S+)/g),
    ]
    expect(installs.map((m) => m[1])).toEqual([MUTANTS_PIN])
    const cache = steps.find((s) => s.uses?.startsWith('actions/cache@'))
    expect(cache?.with?.key).toBe(`cargo-mutants-${MUTANTS_PIN}`)
  })

  it("runs the leg's tests in a step before the mutants, and shards with identical arguments", () => {
    const test = steps.findIndex(
      (s) => s.run?.trim() === 'node tools/checks/src/rust-mutants.mjs baseline',
    )
    const mutants = steps.findIndex((s) => s.run?.includes('pnpm rust:mutants:pr'))
    expect(test).toBeGreaterThan(-1)
    expect(mutants).toBeGreaterThan(test)
    expect(steps[mutants]?.env?.RUST_MUTANTS_BASE).toBe('HEAD^1')
    expect(steps[mutants]?.env?.RUST_MUTANTS_SHARD).toBe(`\${{ matrix.shard }}`)
    expect(ci.jobs['rust-mutants']?.strategy?.['fail-fast']).toBe(false)
  })

  it('hands a leg its packages and tests through env, never into a script body', () => {
    const job = ci.jobs['rust-mutants'] as Job
    expect(job.env?.RUST_MUTANTS_PACKAGES).toBe(`\${{ matrix.packages }}`)
    expect(job.env?.RUST_MUTANTS_TESTS).toBe(`\${{ matrix.tests }}`)
    for (const script of runs(ci, 'rust-mutants')) expect(script).not.toContain('matrix.')
  })

  it('names each leg and its report by the plan, so two groups never share an artifact', () => {
    const job = ci.jobs['rust-mutants'] as Job
    expect(job.name).toBe(`rust-mutants (\${{ matrix.leg }})`)
    const upload = steps.find((s) => s.uses?.startsWith('actions/upload-artifact@'))
    expect(upload?.with?.name).toBe(`rust-mutants-\${{ matrix.key }}`)
  })
})

describe('the rust-mutants legs are planned from the diff and the plan cannot plan none by accident', () => {
  const plan = stepsOf(ci, 'rust-mutants-plan')
  const planStep = plan.find((s) => s.run?.includes('rust-mutants.mjs plan'))

  it('takes its matrix and its skip from the plan job, which it needs', () => {
    const job = ci.jobs['rust-mutants'] as Job
    expect(job.needs).toBe('rust-mutants-plan')
    expect(job.if).toBe("needs.rust-mutants-plan.outputs.total != '0'")
    expect(job.strategy?.matrix?.include).toBe(
      `\${{ fromJSON(needs.rust-mutants-plan.outputs.shards) }}`,
    )
    expect(ci.jobs['ci-gate']?.needs).toContain('rust-mutants-plan')
  })

  it('sizes a pull request against the merge commit first parent and reads the event', () => {
    expect(planStep?.env?.RUST_MUTANTS_BASE).toBe('HEAD^1')
    expect(planStep?.env?.EVENT).toBe(`\${{ github.event_name }}`)
  })

  it('treats a scope step that said nothing as "runs", never as "skip"', () => {
    // An empty output is an unreadable scope; only a stated false may plan none.
    expect(planStep?.env?.SCOPE_RUNS).toBe(`\${{ steps.scope.outputs.run }}`)
    const script = readFileSync(join(REPO_ROOT, 'tools/checks/src/rust-mutants.mjs'), 'utf8')
    expect(script).toContain("process.env.SCOPE_RUNS !== 'false'")
    const scoped = plan.filter((s) => s.if?.includes('steps.scope.outputs.run'))
    expect(scoped.length).toBeGreaterThan(0)
    for (const step of scoped) {
      expect(step.if, step.name).toContain("steps.scope.outputs.run != 'false'")
    }
  })

  it('installs cargo-mutants on exactly the events the planner lists the diff for', () => {
    // A plan without cargo-mutants cannot list the diff and falls back to the
    // whole workspace, which is how a push to main stayed on the full set.
    const before = plan.slice(0, planStep === undefined ? 0 : plan.indexOf(planStep))
    const gated = before.filter((s) => s.if?.includes('github.event_name'))
    expect(gated.map((s) => s.name)).toEqual([
      'Rust toolchain (rust-toolchain.toml)',
      'Restore cargo-mutants',
      'cargo-mutants',
    ])
    for (const step of gated) {
      const events = [...(step.if ?? '').matchAll(/github\.event_name == '([a-z_]+)'/g)].map(
        (m) => m[1],
      )
      expect(events.sort(), step.name).toEqual([...IN_DIFF_EVENTS].sort())
    }
  })

  it('installs cargo-mutants at the pin the job running them does', () => {
    const installs = [
      ...runs(ci, 'rust-mutants-plan')
        .join('\n')
        .matchAll(/cargo-mutants --version (\S+)/g),
    ]
    expect(installs.map((m) => m[1])).toEqual([MUTANTS_PIN])
  })
})

describe('no Rust job sets RUSTFLAGS', () => {
  it.each(RUST_JOBS)('%s', (id) => {
    const envs = [ci.env, ci.jobs[id]?.env, ...stepsOf(ci, id).map((s) => s.env)]
    expect(stepsOf(ci, id).length).toBeGreaterThan(3)
    for (const env of envs) expect(Object.keys(env ?? {})).not.toContain('RUSTFLAGS')
    expect(runs(ci, id).join('\n')).not.toMatch(/\bRUSTFLAGS=/)
  })
})

describe('the PR fuzz job restores the cache entry the nightly saves', () => {
  const cacheStep = (workflow: Workflow, id: string): Step | undefined =>
    stepsOf(workflow, id).find((s) => /^actions\/cache(\/restore)?@/.test(s.uses ?? ''))
  const lines = (value: unknown): string[] =>
    String(value ?? '')
      .split('\n')
      .map((l) => l.trim())
      .filter(Boolean)
      .sort()
  const saved = cacheStep(nightly, 'fuzz')
  const restored = cacheStep(ci, 'rust-fuzz-pr')

  it('restores without saving, so a pull request cannot write the corpus', () => {
    expect(restored?.uses).toMatch(/^actions\/cache\/restore@/)
    expect(saved?.uses).toMatch(/^actions\/cache@/)
  })

  it('restores the same path list, which is part of the cache key', () => {
    expect(lines(saved?.with?.path).length).toBeGreaterThan(1)
    expect(lines(restored?.with?.path)).toEqual(lines(saved?.with?.path))
  })

  it("reads the nightly's key prefix, and the same actions/cache release", () => {
    const prefix = String(saved?.with?.['restore-keys'] ?? '').trim()
    expect(prefix).not.toBe('')
    expect(String(saved?.with?.key)).toMatch(new RegExp(`^${prefix}`))
    expect(String(restored?.with?.['restore-keys']).trim()).toBe(prefix)
    const sha = (uses: string | undefined) => uses?.slice(uses.lastIndexOf('@') + 1)
    expect(sha(restored?.uses)).toBe(sha(saved?.uses))
  })
})

describe('the core-wasm action builds what the rust job builds', () => {
  const action = parseYaml(read('.github/actions/core-wasm/action.yml')) as {
    runs: { steps: Step[] }
  }
  const steps = action.runs.steps
  const keyStep = steps.find((s) => s.name === 'Core wasm cache key')
  const inputs = String(keyStep?.env?.INPUTS ?? '')

  it('installs wasm-bindgen at the version the crate pins, and names it in the key', () => {
    const install = steps.find((s) => s.uses?.startsWith('taiki-e/install-action@'))
    expect(install?.with?.tool).toBe(`wasm-bindgen@${TOOL_PINS['wasm-bindgen']}`)
    expect(install?.with?.fallback).toBe('none')
    expect(keyStep?.run).toContain(`wasm-bindgen-${TOOL_PINS['wasm-bindgen']}-`)
  })

  it.each([
    'crates/**',
    'Cargo.lock',
    'Cargo.toml',
    '.cargo/**',
    'rust-toolchain.toml',
    'tools/checks/src/rust-build-wasm.mjs',
    'packages/core-wasm/scripts/stage-artifacts.mjs',
  ])('keys the cache on %s, an input of the artifact', (path) => {
    expect(inputs).toContain(`'${path}'`)
  })

  it('builds through build:wasm, the path the size ledger measures, and saves under the key it restored', () => {
    expect(
      steps.some(
        (s) => s.run?.trim() === 'pnpm --filter @kamiazya/whiteboard-core-wasm build:wasm',
      ),
    ).toBe(true)
    const restore = steps.find((s) => s.uses?.startsWith('actions/cache/restore@'))
    const save = steps.find((s) => s.uses?.startsWith('actions/cache/save@'))
    expect(save?.with).toEqual(restore?.with)
    expect(restore?.with?.path).toBe('packages/core-wasm/artifacts')
  })

  it('is restored by the stress lane before it reruns a changed node test', () => {
    const stress = stepsOf(ci, 'stress-changed-tests')
    const at = stress.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const run = stress.findIndex((s) => s.name?.startsWith('Stress changed test files'))
    expect(at).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(run)
  })

  it('is what test-unit restores before any of its projects runs, mcp-node included', () => {
    const unit = stepsOf(ci, 'test-unit')
    const at = unit.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const test = unit.findIndex((s) => s.run?.includes('--project=mcp-node'))
    const viewer = unit.findIndex((s) => s.run?.includes('--project=canvas-viewer-node'))
    expect(at).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(test)
    expect(at).toBeLessThan(viewer)
    // Every project installs the core OKF is answered through, so the restore
    // may not wait on the scope naming mcp-node alone.
    expect(unit[at]?.if).toBe("steps.scope.outputs.run == 'true'")
  })

  it('is what test-browser restores before the browser projects run', () => {
    const browser = stepsOf(ci, 'test-browser')
    const at = browser.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const test = browser.findIndex((s) => s.run?.includes('run test-browser'))
    expect(at).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(test)
    // Restored when the browser projects run at all, never only when a
    // narrower scope happens to name the web app.
    expect(browser[at]?.if).toBe("steps.scope.outputs.run == 'true'")
  })

  it('is restored for every stress leg', () => {
    const stress = stepsOf(ci, 'stress-changed-tests')
    const restore = stress.find((s) => s.uses === './.github/actions/core-wasm')
    expect(restore?.if).toBe("steps.changed.outputs.files != ''")
    const runs = stress.filter((s) => s.run?.includes('pnpm exec vitest run'))
    expect(runs).toHaveLength(2)
    for (const run of runs) {
      // No switch is left to set: the realms that run a layout install the core.
      expect(Object.keys(run.env ?? {}).filter((name) => /WHITEBOARD_CORE/.test(name))).toEqual([])
    }
  })

  it('is what test-shared restores before its projects run, each answering OKF through the core', () => {
    const shared = stepsOf(ci, 'test-shared')
    const at = shared.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const test = shared.findIndex((s) => s.run?.includes('run test-shared'))
    expect(at).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(test)
    expect(shared[at]?.if).toBe("steps.scope.outputs.run == 'true'")
  })

  it('is what test-jsdom restores before the web pages run, loaded by the Node process that hosts them', () => {
    const jsdom = stepsOf(ci, 'test-jsdom')
    const at = jsdom.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const test = jsdom.findIndex((s) => s.run?.includes('whiteboard-web test'))
    expect(at).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(test)
    expect(jsdom[at]?.if).toBe("steps.scope.outputs.run == 'true'")
  })

  // Every Node-hosted vitest realm installs the core in its setup file, and the
  // daemon installs it at boot and refuses to start without it, so a job that
  // runs either without the artifact fails on a missing file rather than on a
  // test. This is the list of the jobs that do, and the first step of each that
  // needs it.
  it.each([
    { file: 'ci.yml', workflow: ci, id: 'sbom-npm', first: /--project=mcp-node/ },
    { file: 'ci.yml', workflow: ci, id: 'verify', first: /--project=mcp-smoke/ },
    { file: 'ci.yml', workflow: ci, id: 'verify', first: /pnpm smoke:e2e/ },
    { file: 'ci.yml', workflow: ci, id: 'native-host-windows', first: /smoke:native-host/ },
    { file: 'mutation.yml', workflow: mutation, id: 'pr', first: /stryker run/ },
    { file: 'mutation.yml', workflow: mutation, id: 'weekly', first: /stryker run/ },
    { file: 'sonarqube.yml', workflow: sonarqube, id: 'coverage', first: /pnpm coverage/ },
  ])('$file job $id restores the core before $first', ({ workflow, id, first }) => {
    const steps = stepsOf(workflow, id)
    const at = steps.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const run = steps.findIndex((s) => first.test(s.run ?? ''))
    expect(run, `no step of ${id} matches ${first}`).toBeGreaterThanOrEqual(0)
    expect(at, `${id} never restores the core wasm`).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(run)
  })

  it('has the coverage job build the core from cold, as its pnpm store is, so nothing it runs came from a shared cache', () => {
    const restore = stepsOf(sonarqube, 'coverage').find(
      (s) => s.uses === './.github/actions/core-wasm',
    )
    expect(restore?.with?.['use-cache']).toBe('false')
  })
})

/**
 * The layout switches ADR-0054 step 7 retired (S18g), by every spelling a
 * workflow could set: the daemon's and the web build's. Nothing reads them,
 * so setting one would read as a choice and change nothing.
 */
const RETIRED_CORE_SWITCH =
  /\b(?:VITE_)?WHITEBOARD_CORE(?:_LAYOUT|_MISMATCH|_OKF|_SPATIAL|_FACETS)?\b(?!_)/g

describe('no workflow sets a retired core switch', () => {
  const workflows = readdirSync(join(REPO_ROOT, '.github/workflows')).filter((f) =>
    /\.ya?ml$/.test(f),
  )

  it('reads the workflows', () => {
    expect(workflows).toContain('ci.yml')
  })

  it.each(workflows)('%s names none', (file) => {
    expect(read(`.github/workflows/${file}`).match(RETIRED_CORE_SWITCH) ?? []).toEqual([])
  })

  it('matches every retired spelling and leaves WHITEBOARD_CORE_DIR alone', () => {
    const named = 'WHITEBOARD_CORE: x\nVITE_WHITEBOARD_CORE_LAYOUT: x\nWHITEBOARD_CORE_DIR: /d'
    expect(named.match(RETIRED_CORE_SWITCH)).toEqual([
      'WHITEBOARD_CORE',
      'VITE_WHITEBOARD_CORE_LAYOUT',
    ])
  })
})

describe('a release ships the core wasm it built from cold', () => {
  const action = parseYaml(read('.github/actions/core-wasm/action.yml')) as {
    inputs: Record<string, { default: string }>
    runs: { steps: Step[] }
  }
  const publishing = ['build-mcp', 'build-docker', 'build-web']

  it('lets a job skip the cache entirely, restore and save both', () => {
    expect(action.inputs['use-cache']?.default).toBe('true')
    for (const prefix of ['actions/cache/restore@', 'actions/cache/save@']) {
      const step = action.runs.steps.find((s) => s.uses?.startsWith(prefix))
      expect(step?.if).toContain("inputs.use-cache == 'true'")
    }
  })

  it('stages the notices beside the wasm, which the pack gate requires', () => {
    const notices = action.runs.steps.find((s) => s.run?.includes('cargo xtask notices'))
    expect(notices?.run).toContain('stage:wasm')
    // cargo-about reads metadata --offline for every target it scans, and a
    // cold job has fetched only what the wasm build compiled.
    expect(notices?.run).toMatch(/cargo fetch --locked[\s\S]*cargo xtask notices/)
    const install = action.runs.steps.find(
      (s) =>
        s.uses?.startsWith('taiki-e/install-action@') &&
        String(s.with?.tool).includes('cargo-about'),
    )
    expect(install?.with?.tool).toBe(`cargo-about@${TOOL_PINS['cargo-about']}`)
  })

  it.each(publishing)('%s builds it from cold before anything that packs or builds', (id) => {
    const steps = stepsOf(release, id)
    const at = steps.findIndex((s) => s.uses === './.github/actions/core-wasm')
    expect(at).toBeGreaterThanOrEqual(0)
    expect(steps[at]?.with).toEqual({ 'use-cache': 'false' })
    const firstBuild = steps.findIndex((s) =>
      /pnpm (publish-gate|--filter \S+ build)/.test(s.run ?? ''),
    )
    expect(firstBuild).toBeGreaterThan(at)
  })

  it.each([
    'build-mcp',
    'build-docker',
  ])('%s requires the wasm in the web build rather than omitting it', (id) => {
    expect(release.jobs[id]?.env?.WHITEBOARD_SHIP_CORE_WASM).toBe('1')
  })

  it('build-web requires the wasm on the step that builds the site', () => {
    const build = stepsOf(release, 'build-web').find((s) => s.run?.includes('whiteboard-web build'))
    expect(build?.env?.WHITEBOARD_SHIP_CORE_WASM).toBe('1')
  })
})

describe('verify and packaged-smoke build over the same artifact a release ships', () => {
  it.each([
    'verify',
    'packaged-smoke',
  ])('%s restores it before it builds, and requires it', (id) => {
    const steps = stepsOf(ci, id)
    const at = steps.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const build = steps.findIndex((s) => s.run?.trim() === 'pnpm build')
    expect(at).toBeGreaterThanOrEqual(0)
    expect(at).toBeLessThan(build)
    expect(steps[build]?.env?.WHITEBOARD_SHIP_CORE_WASM).toBe('1')
  })

  it.each([
    ['verify', 'pnpm smoke:packaged'],
    ['packaged-smoke', 'pnpm smoke:distribution:packaged:node'],
  ])('%s runs its packaged smoke over the core the dist carries', (id, command) => {
    const smoke = stepsOf(ci, id).find((s) => s.run?.trim() === command)
    expect(smoke).toBeDefined()
    // No setting points the daemon elsewhere: the packaged artifact answers.
    expect(smoke?.env?.WHITEBOARD_CORE_DIR).toBeUndefined()
  })
})

// The web build and the image's web build route edges with the Rust core by
// default and fail without its wasm, so every workflow that runs one has to
// put the artifact in place first.
describe('every workflow that builds the web app restores the core wasm first', () => {
  // The extension's bridge and read-plane smokes build the web app inside
  // their script (smoke-kit's buildAll), so their step names no build.
  const EXTENSION_WEB_BUILDS = ['smoke:bridge', 'smoke:read-plane']
  const WEB_BUILD = new RegExp(
    `whiteboard-web build|pnpm build\\b|publish:dry-run:docker|whiteboard-extension (${EXTENSION_WEB_BUILDS.join('|')})\\b`,
  )

  it('names every extension smoke whose script builds the web app', () => {
    const scripts = (
      JSON.parse(read('apps/extension/package.json')) as { scripts: Record<string, string> }
    ).scripts
    const building = Object.entries(scripts)
      .filter(([, command]) => {
        const file = /node (scripts\/\S+\.mjs)/.exec(command)?.[1]
        return file !== undefined && /\bbuildAll\(\)/.test(read(`apps/extension/${file}`))
      })
      .map(([name]) => name)
    // smoke:bridge:firefox reuses the Chromium smoke's build (BRIDGE_SMOKE_PREBUILT).
    expect(building.filter((name) => name !== 'smoke:bridge:firefox').sort()).toEqual(
      [...EXTENSION_WEB_BUILDS].sort(),
    )
  })

  it.each([
    { file: 'preview-pr-build.yml', workflow: previewPr, id: 'build' },
    { file: 'deploy-preview.yml', workflow: previewLatest, id: 'build-latest' },
    { file: 'ci.yml', workflow: ci, id: 'dry-run-docker' },
    { file: 'ci.yml', workflow: ci, id: 'extension-smokes' },
  ])('$file job $id', ({ workflow, id }) => {
    const steps = stepsOf(workflow, id)
    const at = steps.findIndex((s) => s.uses === './.github/actions/core-wasm')
    const build = steps.findIndex((s) => WEB_BUILD.test(s.run ?? ''))
    expect(at).toBeGreaterThanOrEqual(0)
    expect(build).toBeGreaterThan(at)
  })

  it('has no other job that builds the web app without it', () => {
    const builders = [
      ['ci.yml', ci],
      ['release.yml', release],
      ['preview-pr-build.yml', previewPr],
      ['deploy-preview.yml', previewLatest],
    ] as const
    const unrestored = builders.flatMap(([file, workflow]) =>
      Object.entries(workflow.jobs).flatMap(([id, job]) => {
        const steps = job.steps ?? []
        const build = steps.findIndex((s) => WEB_BUILD.test(s.run ?? ''))
        const at = steps.findIndex((s) => s.uses === './.github/actions/core-wasm')
        return build >= 0 && (at < 0 || at > build) ? [`${file}#${id}`] : []
      }),
    )
    expect(unrestored).toEqual([])
  })

  it('has a dry-run image build that requires the wasm, as the release image does', () => {
    expect(read('packages/mcp-server/scripts/release/publish-dry-run-docker.mjs')).toContain(
      'WHITEBOARD_SHIP_CORE_WASM=1',
    )
  })
})

// The nightly fuzzes every registry target back to back. A fixed time per
// target grows the run with every target added until the job's timeout
// cancels it, and a cancelled run saves no corpus and reports no finding:
// it reads as "cancelled", not as red. So the run is given one budget that
// the script divides between the targets, and the budget leaves the job room
// for what follows the fuzzing. Measured with 11 targets: build 1 min,
// corpus minimisation 5 min, coverage 2 min.
describe('the nightly fuzz run fits its timeout whatever the target count', () => {
  const job = nightly.jobs.fuzz as Job & { 'timeout-minutes'?: number }
  const env = job.env ?? {}

  it('sets one budget for every target rather than a time per target', () => {
    expect(Object.keys(env)).not.toContain('RUST_FUZZ_SECONDS')
    expect(Number(env.RUST_FUZZ_BUDGET_SECONDS)).toBeGreaterThan(0)
    expect(read('tools/checks/src/rust-fuzz.mjs')).toContain('process.env.RUST_FUZZ_BUDGET_SECONDS')
  })

  it('leaves 30 minutes of the timeout for setup, minimisation and coverage', () => {
    const budgetMinutes = Number(env.RUST_FUZZ_BUDGET_SECONDS) / 60
    expect(budgetMinutes + 30).toBeLessThanOrEqual(Number(job['timeout-minutes']))
  })
})
