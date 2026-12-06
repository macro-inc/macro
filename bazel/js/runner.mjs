// Runs one JS tool (tsc, Vitest, Vite, Biome, oxlint) inside a private work
// tree that holds only the action's declared inputs, so the tool cannot read a
// source file the target did not declare.
//
// 1. Copies every declared input to <work>/<workspace path>. Copies, not
//    symlinks: Vite and Vitest resolve symlinks, and a resolved source path
//    outside the work tree would find the developer's node_modules and
//    undeclared files. Files unchanged for CLONE_AFTER_MS are block-cloned;
//    recent ones are read and written, because a clone (FICLONE or
//    copy_file_range) of data ZFS has not synced yet waits for the next
//    transaction group, which took 1-3 minutes on the loaded benchmark host.
// 2. Builds <work>/node_modules (and each workspace's nested node_modules) as a
//    directory of links into the @npm install, except workspace packages,
//    which link to their copies in the work tree.
// 3. Runs the tool with a fixed environment, writes its output to the log, and
//    moves the declared outputs into place (same filesystem: a rename).
//
// usage: node runner.mjs <spec.json>   (spec written by bazel/js/defs.bzl)

process.env.UV_THREADPOOL_SIZE ??= '32';

import { spawn } from 'node:child_process';
import {
  closeSync,
  constants,
  createReadStream,
  createWriteStream,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
  writeSync,
} from 'node:fs';
import { copyFile, readFile, stat, writeFile } from 'node:fs/promises';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { pipeline } from 'node:stream/promises';

const started = performance.now();
const spec = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const work = resolve(spec.work);
const npm = dirname(realpathSync(spec.npm_stamp));
// The Bazel state directory (the parent of --output_user_root) when Bazel runs
// with the experiment's layout, else the output base: where tool caches that
// outlive an action (Vitest's module cache) live. execroot/_main is the cwd.
const outputUserRoot = resolve('../../..');
const state = basename(outputUserRoot) === 'root' ? dirname(outputUserRoot) : resolve('../..');
const timings = [];
const mark = (phase, since) => timings.push(`${phase} ${((performance.now() - since) / 1000).toFixed(2)}s`);

// Removing 25k files takes 5-25 s on a loaded ZFS pool: move a work tree out of
// the way (same filesystem) and delete it in a detached, low-priority process.
const discard = (dir) => {
  if (!existsSync(dir)) return;
  const trash = join(state, 'js-trash', `${basename(dir)}-${process.pid}-${Date.now()}`);
  mkdirSync(dirname(trash), { recursive: true });
  renameSync(dir, trash);
  const rm = "require('os').setPriority(19); require('fs').rmSync(process.argv[1], { recursive: true, force: true })";
  spawn(process.execPath, ['-e', rm, trash], { detached: true, stdio: 'ignore' }).unref();
};

discard(work);
mkdirSync(work, { recursive: true });

// 1. Declared inputs.
let t = performance.now();
const lines = readFileSync(spec.inputs, 'utf8').split('\n').filter(Boolean);
const made = new Set();
const ensureDir = (dir) => {
  if (made.has(dir)) return;
  mkdirSync(dir, { recursive: true });
  for (let d = dir; d.length > work.length && !made.has(d); d = dirname(d)) made.add(d);
};
const copies = [];
for (let i = 0; i < lines.length; i += 2) {
  const [from, rel] = [lines[i], lines[i + 1]];
  const to = join(work, rel);
  ensureDir(dirname(to));
  copies.push([from, to]);
}
const CLONE_AFTER_MS = 15 * 60 * 1000;
const cloneBefore = Date.now() - CLONE_AFTER_MS;
let next = 0;
let written = 0;
await Promise.all(
  Array.from({ length: 64 }, async () => {
    while (next < copies.length) {
      const [from, to] = copies[next++];
      const st = await stat(from);
      if (st.mtimeMs < cloneBefore) {
        await copyFile(from, to, constants.COPYFILE_FICLONE);
      } else if (st.size > 256 << 20) {
        // readFile stops at 2 GiB; stream big recent files instead.
        await pipeline(createReadStream(from), createWriteStream(to, { mode: st.mode & 0o777 }));
        written++;
      } else {
        await writeFile(to, await readFile(from), { mode: st.mode & 0o777 });
        written++;
      }
    }
  })
);
mark(`copy ${copies.length} inputs (${written} recent, written)`, t);

// 2. node_modules link farms.
t = performance.now();
const links = JSON.parse(readFileSync(spec.npm_links, 'utf8'));
const workspaceLinks = new Map(links.workspace_links);
const scopesWithWorkspaceLinks = new Set(links.workspace_links.map(([link]) => dirname(link)));
let linked = 0;
const link = (rel) => {
  const at = join(work, rel);
  const workspaceTarget = workspaceLinks.get(rel);
  const target = workspaceTarget === undefined ? join(npm, rel) : relative(dirname(at), join(work, workspaceTarget));
  symlinkSync(target, at);
  linked++;
};
for (const dir of links.node_modules_dirs) {
  ensureDir(join(work, dir));
  for (const entry of readdirSync(join(npm, dir))) {
    const rel = `${dir}/${entry}`;
    if (scopesWithWorkspaceLinks.has(rel)) {
      ensureDir(join(work, rel));
      for (const scoped of readdirSync(join(npm, rel))) link(`${rel}/${scoped}`);
    } else {
      link(rel);
    }
  }
}
// Every package resolves (realpath) into the @npm repository, outside the work
// tree, where Vite's server.fs.allow (the workspace root) denies `?raw`, `?url`
// and svg imports from packages ("Denied ID"). Vite also allows pnpm's virtual
// store, named in node_modules/.modules.yaml, which it parses as JSON: name the
// repository there, the way pnpm names a store outside the workspace.
writeFileSync(join(work, 'node_modules/.modules.yaml'), `${JSON.stringify({ virtualStoreDir: npm })}\n`);
mark(`link ${linked} node_modules entries`, t);

// 3. The tool.
const fill = (s) =>
  s
    .replaceAll('{work}', work)
    .replaceAll('{npm}', npm)
    .replaceAll('{node}', resolve(spec.node))
    .replaceAll('{bun}', resolve(spec.bun))
    .replaceAll('{state}', state);
const home = join(work, '.home');
const tmp = join(work, '.tmp');
mkdirSync(home);
mkdirSync(tmp);
const env = {
  // The pinned Node and Bun first, then the action's PATH (the dev shell's Nix
  // store paths, then //bazel/js:extra_path's git and hostname; tests spawn
  // bash, just, coreutils, git).
  PATH: [dirname(resolve(spec.node)), dirname(resolve(spec.bun)), join(work, 'node_modules/.bin'), process.env.PATH]
    .filter(Boolean)
    .join(':'),
  HOME: home,
  TMPDIR: tmp,
  // As under a login shell. Without SHLVL, a `bash -c` whose stdin is a socket
  // (libuv's pipes for spawn) takes itself for an ssh session and sources
  // /etc/bashrc, which fails under `set -u` (scripts/ios-native-env.test.ts).
  SHLVL: '1',
  NO_COLOR: '1',
  FORCE_COLOR: '0',
};
for (const [name, value] of Object.entries(spec.env)) env[name] = fill(value);
const [command, ...args] = spec.argv.map(fill);

t = performance.now();
const log = openSync(spec.log, 'w');
const code = await new Promise((done, fail) => {
  const child = spawn(command, args, { cwd: join(work, spec.cwd), env, stdio: ['ignore', log, log] });
  child.on('error', fail);
  child.on('exit', (status, signal) => done(signal ? 128 : status));
});
mark(`${spec.mnemonic} exit ${code}`, t);

if (code === 0) {
  t = performance.now();
  for (const [rel, out] of spec.outputs) {
    const from = join(work, rel);
    if (!existsSync(from)) {
      writeSync(log, `\nrunner: the tool did not write ${rel}\n`);
      closeSync(log);
      process.exit(1);
    }
    rmSync(out, { recursive: true, force: true });
    renameSync(from, out);
  }
  mark('move outputs', t);
}

if (!spec.keep_work) {
  t = performance.now();
  discard(work);
  mark('discard work tree', t);
}
mark('total', started);
writeSync(log, `\nrunner: ${timings.join(', ')}\n`);
closeSync(log);

if (spec.status) {
  // A test action: the result (pass or fail) is the output, cached like any
  // other; js_check_test turns it into the test's verdict.
  writeFileSync(spec.status, `${code}\n`);
} else if (code !== 0) {
  process.stderr.write(readFileSync(spec.log, 'utf8').slice(-20000));
  process.exit(code);
}
