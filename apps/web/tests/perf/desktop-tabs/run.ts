// Desktop tabs benchmark: one command, see README.md.
//
//   bun tests/perf/desktop-tabs/run.ts --instance <stack> [--app-dir <worktree>/apps/web] ...
//
// Outside the namespace (this process): read the stack's ports, build the
// app under test with tabs turned on (vite.bench.config.ts) and stage it as
// the stack's static frontend. Then it runs itself again with `--inner`, in
// a memory-capped systemd scope and inside
// tests/view-parity/isolated-network.sh, where Chromium sees no host network
// changes and the pid namespace holds only the measured browser.
import { spawnSync } from 'node:child_process';
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { type BenchConfig, runBench } from './bench';
import { runDiagnosis } from './diagnose';

const HERE = import.meta.dir;
const REPO = resolve(HERE, '../../../../..');

const { values } = parseArgs({
  options: {
    instance: { type: 'string' },
    'app-dir': { type: 'string' },
    'stack-repo': { type: 'string' },
    label: { type: 'string' },
    out: { type: 'string' },
    repeats: { type: 'string', default: '3' },
    'phase-seconds': { type: 'string', default: '60' },
    'switch-cycles': { type: 'string', default: '20' },
    'memory-max': { type: 'string', default: '6G' },
    chromium: { type: 'string' },
    'skip-build': { type: 'boolean', default: false },
    'reuse-seed': { type: 'string' },
    diagnose: { type: 'string' },
    'trace-seconds': { type: 'string', default: '20' },
    inner: { type: 'string' },
    help: { type: 'boolean', default: false },
  },
});

function run(
  command: string,
  args: string[],
  cwd: string,
  env: Record<string, string> = {}
): string {
  const result = spawnSync(command, args, {
    cwd,
    env: { ...process.env, ...env },
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.status !== 0) {
    throw new Error(
      `${command} ${args.join(' ')} failed (${result.status}) in ${cwd}`
    );
  }
  return result.stdout.trim();
}

function gitInfo(dir: string) {
  return {
    commit: run('git', ['rev-parse', '--short=12', 'HEAD'], dir),
    branch: run('git', ['rev-parse', '--abbrev-ref', 'HEAD'], dir),
  };
}

/**
 * Generates the app's wasm packages (agent-fold, cache_wasm and the other
 * `just ensure-*-wasm` outputs) as the stack does before its own build.
 * They are gitignored, so a fresh worktree has none, and `vite build`
 * succeeds without them while the bundle then fails at runtime (agent
 * sessions don't load). The step is a no-op when they are current.
 */
function prepareApp(appDir: string) {
  const workspace = resolve(appDir, '../..');
  if (!existsSync(join(workspace, 'node_modules'))) {
    throw new Error(
      `${workspace} has no node_modules: run \`bun install --frozen-lockfile\` there first`
    );
  }
  try {
    run('bun', ['run', 'dev:prepare'], appDir, {
      WASM_PKG_CACHE_DIR:
        process.env.WASM_PKG_CACHE_DIR ??
        join(homedir(), '.cache/macro-local/wasm-pkgs'),
    });
  } catch (error) {
    throw new Error(
      `generating ${appDir}'s wasm packages (\`bun run dev:prepare\`) failed; the bundle would not work without them`,
      { cause: error }
    );
  }
}

/**
 * Builds the app in `appDir` as the stack builds its static frontend, plus
 * the rewrite that turns desktop tabs on, into `outDir`.
 */
function buildBundle(appDir: string, outDir: string) {
  prepareApp(appDir);
  const config = join(appDir, '.desktop-tabs-bench.vite.config.ts');
  copyFileSync(join(HERE, 'vite.bench.config.ts'), config);
  try {
    run('bun', ['x', 'vite', 'build', '-c', config], appDir, {
      MODE: 'development',
      NODE_ENV: 'production',
      VITE_LOCAL_SERVERS: 'ALL',
      VITE_LOCAL_BACKEND_ORIGIN: 'same-origin',
      VITE_LOCAL_ONLY: 'true',
      VITE_AI_EDITING_WORKER_URL: '/ai-editing',
      VITE_LOCAL_STACK: 'true',
      VITE_ENABLE_DESKTOP_TABS: 'true',
      DESKTOP_TABS_BENCH_OUT_DIR: outDir,
    });
  } finally {
    rmSync(config, { force: true });
  }
  // What `bun run build`'s postbuild steps add that the page reads.
  const index = join(outDir, 'index.html');
  writeFileSync(
    index,
    readFileSync(index, 'utf8').replaceAll(
      '__MACRO_BUNDLE_BUILD__',
      String(Date.now())
    )
  );
}

/**
 * Replaces the staged frontend's contents in place: the proxy container
 * bind-mounts that directory, so replacing the directory itself would leave
 * the container serving the old one.
 */
function stage(bundle: string, staged: string) {
  if (!existsSync(staged)) {
    throw new Error(
      `${staged} is missing: start the stack with --static-frontend`
    );
  }
  for (const entry of readdirSync(staged))
    rmSync(join(staged, entry), { recursive: true, force: true });
  for (const entry of readdirSync(bundle))
    cpSync(join(bundle, entry), join(staged, entry), { recursive: true });
}

async function outer() {
  if (values.help || !values.instance) {
    console.log(readFileSync(join(HERE, 'README.md'), 'utf8'));
    process.exit(values.help ? 0 : 1);
  }
  const instance = values.instance;
  const stackRepo = resolve(values['stack-repo'] ?? REPO);
  const appDir = resolve(values['app-dir'] ?? join(REPO, 'apps/web'));

  const status = JSON.parse(
    run(
      'just',
      ['run_local', 'status', '--instance', instance, '--json'],
      stackRepo
    )
  ) as { phase: string; proxy_url: string; frontend: string; project: string };
  if (status.phase !== 'ready')
    throw new Error(`stack ${instance} is ${status.phase}, not ready`);
  if (status.frontend !== 'static') {
    throw new Error(
      `stack ${instance} serves its frontend from ${status.frontend}; restart it with --static-frontend (see README.md)`
    );
  }
  const proxyPort = new URL(status.proxy_url).port;
  const emulatorPort = run(
    'docker',
    ['compose', '-p', status.project, 'port', 'model_emulator', '8080'],
    stackRepo
  )
    .split(':')
    .at(-1);
  if (!emulatorPort)
    throw new Error(
      'the stack runs no model emulator (does it have a real Gemini key?)'
    );

  const app = { dir: appDir, ...gitInfo(appDir) };
  const label = values.label ?? app.branch;
  const out = resolve(
    values.out ??
      join(
        REPO,
        'apps/web/tests/perf/desktop-tabs/results',
        `${new Date().toISOString().replace(/[:.]/g, '-')}-${label.replace(/[^\w.-]+/g, '_')}`
      )
  );
  mkdirSync(out, { recursive: true });

  const staged = join(stackRepo, 'infra/local/generated', instance, 'frontend');
  if (!values['skip-build']) {
    const bundle = join(out, 'bundle');
    console.log(
      `[desktop-tabs] building ${appDir} (${app.branch} @ ${app.commit})`
    );
    buildBundle(appDir, bundle);
    stage(bundle, staged);
    rmSync(bundle, { recursive: true, force: true });
  }

  const chromium =
    values.chromium ??
    join(
      run(
        'nix',
        ['build', '--no-link', '--print-out-paths', 'nixpkgs#chromium'],
        REPO
      ),
      'bin/chromium'
    );

  const config: BenchConfig = {
    label,
    origin: `https://localhost:${proxyPort}`,
    modelEmulatorUrl: `http://localhost:${emulatorPort}`,
    chromium,
    memoryMax: values['memory-max'] ?? '6G',
    repeats: Number(values.repeats),
    phaseSeconds: Number(values['phase-seconds']),
    switchCycles: Number(values['switch-cycles']),
    outDir: out,
    frontendDir: staged,
    reuseSeed: values['reuse-seed'] && resolve(values['reuse-seed']),
    diagnose: values.diagnose
      ? {
          variants: values.diagnose.split(','),
          traceSeconds: Number(values['trace-seconds']),
        }
      : undefined,
    app,
    stack: { instance, origin: status.proxy_url, ...gitInfo(stackRepo) },
  };
  const configPath = join(out, 'config.json');
  writeFileSync(configPath, JSON.stringify(config, null, 2));

  // Nix Chromium refuses the dev shell's library path.
  const env = { ...process.env };
  delete env.LD_LIBRARY_PATH;
  // The scope caps the browser's memory (and the harness's, which shares
  // it); the namespace isolates its network and process list.
  const inner = spawnSync(
    'systemd-run',
    [
      '--user',
      '--scope',
      '--quiet',
      '--collect',
      '-p',
      `MemoryMax=${config.memoryMax}`,
      '--',
      join(REPO, 'apps/web/tests/view-parity/isolated-network.sh'),
      `${proxyPort} ${emulatorPort}`,
      process.execPath,
      join(HERE, 'run.ts'),
      '--inner',
      configPath,
    ],
    { stdio: 'inherit', env }
  );
  if (inner.status !== 0) process.exit(inner.status ?? 1);
  if (config.diagnose) {
    console.log(`[desktop-tabs] diagnosis: ${out}/diagnosis.md`);
    return;
  }
  console.log(readFileSync(join(out, 'summary.md'), 'utf8'));
  console.log(`[desktop-tabs] results: ${out}/results.json`);
}

if (values.inner) {
  const config = JSON.parse(readFileSync(values.inner, 'utf8')) as BenchConfig;
  if (config.diagnose) {
    await runDiagnosis(
      config,
      config.diagnose.variants,
      config.phaseSeconds,
      config.diagnose.traceSeconds
    );
  } else {
    await runBench(config);
  }
} else {
  await outer();
}
