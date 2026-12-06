// Builds one wasm-pack package for bazel/js/wasm.bzl: the apps/web justfile's
// `build-*-wasm` command, run against the workspace's crates, writing into the
// action's output directory.
//
// The action runs unsandboxed in the execroot, whose top-level entries link to
// the workspace, so realpath(Cargo.toml) names the workspace. Cargo's target
// directories, CARGO_HOME and wasm-pack's cache live in the Bazel state
// directory (the parent of --output_user_root), shared by every worktree, so a
// rebuild is incremental and a second worktree reuses compiled dependencies.
//
// With WASM_PKG_CACHE_DIR in the action env (from //bazel/js:wasm_machine_cache;
// the bazelrc writer points it at the machine cache `just run_local` fills,
// ~/.cache/macro-local/wasm-pkgs),
// an entry named <package>-<key> is copied instead of building: the key is the
// one apps/web/scripts/cached-wasm-build.sh names entries by. Read only.
//
// usage: node wasm_pack.mjs <spec.json>

import { spawnSync } from 'node:child_process';
import { closeSync, cpSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, realpathSync, rmSync, writeSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';

const started = performance.now();
const spec = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const { pkg } = spec;
const p = spec.spec;
const repo = dirname(realpathSync('Cargo.toml'));
const out = resolve(spec.out);

// execroot/_main -> output base -> output user root -> state dir.
const outputUserRoot = resolve(process.cwd(), '../../..');
const state = basename(outputUserRoot) === 'root' ? dirname(outputUserRoot) : join(resolve(process.cwd(), '../..'), 'wasm-state');
const cargoState = join(state, 'wasm-cargo');
const home = join(cargoState, 'home');
mkdirSync(home, { recursive: true });

const env = {
  PATH: process.env.PATH ?? '',
  HOME: home,
  CARGO_HOME: join(home, '.cargo'),
  CARGO_TARGET_DIR: join(cargoState, 'target', p.target),
  CARGO_BUILD_JOBS: '8',
  CARGO_TERM_COLOR: 'never',
  WASM_PACK_CACHE: join(home, '.wasm-pack'),
  TMPDIR: join(cargoState, 'tmp'),
};
mkdirSync(env.TMPDIR, { recursive: true });
for (const kv of p.env) {
  const i = kv.indexOf('=');
  env[kv.slice(0, i)] = kv.slice(i + 1);
}
// Everything else the dev shell exports for C builds (the Nix cc wrapper's
// variables), as action env.
for (const [name, value] of Object.entries(process.env)) {
  if (!(name in env) && (name.startsWith('NIX_') || name.endsWith('_PATH') || name.startsWith('CFLAGS_') || name.startsWith('CXXFLAGS_') || name === 'SOURCE_DATE_EPOCH' || name === 'LIBCLANG_PATH' || name === 'BINDGEN_EXTRA_CLANG_ARGS')) {
    env[name] = value;
  }
}

const argv = ['build', join(repo, p.crate), '--target', 'web', ...p.profile, '--out-dir', out, ...p.cargo_args];
const key = readFileSync(spec.key, 'utf8').trim();
const log = openSync(spec.log, 'w');
writeSync(log, `wasm-pack ${pkg} (key ${key})\nrepo ${repo}\nCARGO_TARGET_DIR ${env.CARGO_TARGET_DIR}\nwasm-pack ${argv.join(' ')}\n\n`);
rmSync(out, { recursive: true, force: true });
const machineEntry = process.env.WASM_PKG_CACHE_DIR ? join(process.env.WASM_PKG_CACHE_DIR, `${pkg}-${key}`) : '';
if (machineEntry && existsSync(machineEntry)) {
  cpSync(machineEntry, out, { recursive: true });
  writeSync(log, `restored from ${machineEntry}\nwasm_pack: exit 0, ${((performance.now() - started) / 1000).toFixed(1)}s\n`);
  closeSync(log);
  process.exit(0);
}
const result = spawnSync('wasm-pack', argv, { cwd: repo, env, stdio: ['ignore', log, log] });
const code = result.error ? 127 : (result.status ?? 128);
if (result.error) writeSync(log, `\n${result.error.stack}\n`);
if (code === 0 && (!existsSync(out) || readdirSync(out).length === 0)) {
  writeSync(log, `\nwasm-pack wrote nothing to ${out}\n`);
}
writeSync(log, `\nwasm_pack: exit ${code}, ${((performance.now() - started) / 1000).toFixed(1)}s\n`);
closeSync(log);
if (code !== 0) {
  process.stderr.write(readFileSync(spec.log, 'utf8').slice(-20000));
  process.exit(code);
}
