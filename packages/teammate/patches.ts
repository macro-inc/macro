/**
 * The boot's patches: run by the agent's launcher before anything imports a
 * package, with the image's packages and the workspace. The workspace's
 * `node_modules` becomes a link: to the image's packages when the teammate
 * has no patches (or none applies), else to a directory under
 * `node_modules.d/` of links to them, each patched package a copy with its
 * patch applied (`behavior/capabilities/patches/overlay.ts`). The link is
 * swapped in one rename, so a boot never sees half an overlay. It writes
 * what became of each patch to `state/run/patches/status.json`, prints one
 * line, and exits 0 whatever a patch does: one that doesn't apply, or
 * can't be tried, leaves its package unpatched, and anything that goes
 * wrong with the overlay itself leaves the image's packages, said in the
 * status's `problem`.
 *
 *     bun patches.ts --workspace <dir> --modules <image node_modules> [--off]
 *
 * `--off` skips every patch: the launcher passes it after a boot with
 * patches came up unhealthy.
 */
// Bun before 1.4.2 has no Temporal: drop the polyfill once the repo's Bun has it.
import 'temporal-polyfill/global';
import {
  chmod,
  cp,
  lstat,
  mkdir,
  readdir,
  readFile,
  realpath,
  rename,
  rm,
  symlink,
  writeFile,
} from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { parseArgs } from 'node:util';
import { z } from 'zod';
import {
  owner,
  patchesDirectory,
  recordsFile,
  statusFile,
} from './behavior/capabilities/patches/config.ts';
import {
  applyError,
  type Inspected,
  outcome,
  patched,
  refusal,
  summary,
  triedStatus,
} from './behavior/capabilities/patches/overlay.ts';
import {
  type BootPatches,
  type PatchOutcome,
  type PatchRecord,
  PatchRecords,
  patchFile,
} from './behavior/capabilities/patches/records.ts';
import { state } from './behavior/context/state.ts';

const Installed = z.object({ version: z.string().min(1) });

/** Built overlays, beside the link to the current one. */
const overlaysDirectory = 'node_modules.d';

const isMissing = (error: unknown): boolean =>
  error instanceof Error && 'code' in error && error.code === 'ENOENT';

/** A file's text, undefined only when there is no file: any other error throws. */
const readText = (path: string): Promise<string | undefined> =>
  readFile(path, 'utf8').catch((error: unknown) => {
    if (isMissing(error)) return undefined;
    throw error;
  });

const errorClass = (error: unknown): string =>
  error instanceof Error && 'code' in error && typeof error.code === 'string'
    ? error.code
    : error instanceof SyntaxError
      ? 'unreadable JSON'
      : 'an error';

/**
 * Runs git on a package copy as a plain patch tool: the ceiling stops git
 * finding the workspace's repository above it, so the patch's paths are the
 * package's own.
 */
const git = async (
  directory: string,
  args: readonly string[]
): Promise<{
  readonly ok: boolean;
  readonly out: string;
  readonly err: string;
}> => {
  const child = Bun.spawn(['git', ...args], {
    cwd: directory,
    env: { ...process.env, GIT_CEILING_DIRECTORIES: dirname(directory) },
    stdout: 'pipe',
    stderr: 'pipe',
  });
  const [out, err, code] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ]);
  return { ok: code === 0, out, err };
};

/** A patch as git reads it: the paths it would write and what else it does. */
const inspect = async (
  directory: string,
  patch: string,
  bytes: number
): Promise<Inspected | string> => {
  const numstat = await git(directory, ['apply', '--numstat', '-z', patch]);
  if (!numstat.ok) return applyError(numstat.err);
  const shown = await git(directory, ['apply', '--summary', patch]);
  if (!shown.ok) return applyError(shown.err);
  const records = numstat.out.split('\0').filter((entry) => entry !== '');
  return {
    paths: records.map((entry) => entry.split('\t').at(-1) ?? ''),
    binary: records.some((entry) => entry.startsWith('-\t')),
    summary: shown.out,
    bytes,
  };
};

/** Makes a copy of the image's read-only files writable, so it can be patched and removed. */
const writable = async (path: string): Promise<void> => {
  const stat = await lstat(path);
  if (stat.isSymbolicLink()) return;
  await chmod(path, stat.mode | 0o200);
  if (stat.isDirectory())
    for (const entry of await readdir(path)) await writable(join(path, entry));
};

/** Removes what may be a read-only tree. */
const remove = async (path: string): Promise<void> => {
  if ((await lstat(path).catch(() => undefined)) === undefined) return;
  await writable(path).catch(() => undefined);
  await rm(path, { recursive: true, force: true });
};

/** A directory of links to every package in `modules`, scoped ones one level down. */
const linkAll = async (modules: string, into: string): Promise<void> => {
  await mkdir(into, { recursive: true });
  for (const entry of await readdir(modules, { withFileTypes: true })) {
    const from = join(modules, entry.name);
    if (entry.name.startsWith('@') && entry.isDirectory()) {
      await mkdir(join(into, entry.name));
      for (const scoped of await readdir(from))
        await symlink(join(from, scoped), join(into, entry.name, scoped));
    } else await symlink(from, join(into, entry.name));
  }
};

/** Points the workspace's `node_modules` at `target` in one rename. */
const pointAt = async (workspace: string, target: string): Promise<void> => {
  const link = join(workspace, 'node_modules');
  const fresh = `${link}.${crypto.randomUUID()}`;
  await symlink(target, fresh);
  // A directory there is from before overlays: set aside, then removed.
  if ((await lstat(link).catch(() => undefined))?.isDirectory() === true) {
    await mkdir(join(workspace, overlaysDirectory), { recursive: true });
    await rename(link, join(workspace, overlaysDirectory, crypto.randomUUID()));
  }
  await rename(fresh, link);
};

/** Every built overlay but `keep`. */
const prune = async (workspace: string, keep?: string): Promise<void> => {
  const directory = join(workspace, overlaysDirectory);
  for (const name of await readdir(directory).catch(() => []))
    if (join(directory, name) !== keep) await remove(join(directory, name));
};

type Paths = {
  readonly workspace: string;
  readonly modules: string;
  readonly overlay: string;
};

/** Tries one patch on its package in the overlay: the copy stays only if it applied. */
const tryPatch = async (
  record: PatchRecord,
  { workspace, modules, overlay }: Paths
): Promise<PatchOutcome> => {
  const patchPath = join(
    workspace,
    patchesDirectory,
    patchFile(record.package, record.version)
  );
  const text = await readText(patchPath);
  if (text === undefined)
    return outcome(record, 'failed', undefined, 'no patch file');
  const real = await realpath(join(modules, record.package)).catch(
    (error: unknown) => {
      if (isMissing(error)) return undefined;
      throw error;
    }
  );
  if (real === undefined)
    return outcome(record, 'failed', undefined, 'not installed');
  const manifest = await readText(join(real, 'package.json'));
  const installed = Installed.safeParse(
    manifest === undefined ? undefined : JSON.parse(manifest)
  );
  if (!installed.success)
    return outcome(record, 'failed', undefined, 'no installed version');
  const version = installed.data.version;
  const copy = join(overlay, record.package);
  await rm(copy, { force: true });
  await cp(real, copy, { recursive: true, verbatimSymlinks: true });
  await writable(copy);
  const unpatched = async (
    status: PatchOutcome['status'],
    reason: string
  ): Promise<PatchOutcome> => {
    await remove(copy);
    await symlink(real, copy);
    return outcome(record, status, version, reason);
  };
  const inspected = await inspect(
    copy,
    patchPath,
    new TextEncoder().encode(text).length
  );
  if (typeof inspected === 'string') return unpatched('failed', inspected);
  const refused = refusal(record.package, inspected);
  if (refused !== undefined) return unpatched('refused', refused);
  const forward = await git(copy, ['apply', '--check', patchPath]);
  const reverse = forward.ok
    ? undefined
    : await git(copy, ['apply', '--reverse', '--check', patchPath]);
  const status = triedStatus({
    record,
    installed: version,
    forward: forward.ok,
    reverse: reverse?.ok === true,
  });
  if (status === 'upstreamed')
    return unpatched(status, 'the installed version already has it');
  if (!patched(status)) return unpatched(status, applyError(forward.err));
  const applied = await git(copy, ['apply', patchPath]);
  if (!applied.ok) return unpatched('failed', applyError(applied.err));
  return outcome(record, status, version);
};

/** The records in `patches/patches.json`, or why they can't be read. */
const readRecords = async (
  workspace: string
): Promise<readonly PatchRecord[] | string> => {
  const text = await readText(join(workspace, patchesDirectory, recordsFile));
  if (text === undefined) return [];
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    return `${patchesDirectory}/${recordsFile} isn't JSON`;
  }
  const parsed = PatchRecords.safeParse(json);
  return parsed.success
    ? parsed.data.patches
    : `${patchesDirectory}/${recordsFile} isn't valid`;
};

/**
 * Builds the workspace's packages for this boot and says what became of
 * each patch. It never throws: what fails leaves the image's packages.
 */
export const buildOverlay = async ({
  workspace,
  modules,
  off,
  now,
}: {
  readonly workspace: string;
  readonly modules: string;
  readonly off: boolean;
  readonly now: () => Temporal.Instant;
}): Promise<BootPatches> => {
  const at = now().toString();
  const mode = off ? 'off' : 'on';
  const plain = async (
    patches: readonly PatchOutcome[],
    problem?: string
  ): Promise<BootPatches> => {
    await pointAt(workspace, modules);
    await prune(workspace);
    return {
      at,
      mode,
      modules,
      patches: [...patches],
      ...(problem === undefined ? {} : { problem }),
    };
  };
  try {
    const records = await readRecords(workspace);
    if (typeof records === 'string') return await plain([], records);
    if (records.length === 0) return await plain([]);
    if (off)
      return await plain(
        records.map((record) =>
          outcome(
            record,
            'skipped',
            undefined,
            'the last boot with patches came up unhealthy'
          )
        )
      );
    const overlay = join(workspace, overlaysDirectory, crypto.randomUUID());
    await linkAll(modules, overlay);
    const outcomes: PatchOutcome[] = [];
    for (const record of records)
      outcomes.push(
        await tryPatch(record, { workspace, modules, overlay }).catch(
          (error: unknown) =>
            outcome(
              record,
              'failed',
              undefined,
              `couldn't be tried: ${errorClass(error)}`
            )
        )
      );
    if (!outcomes.some(({ status }) => patched(status)))
      return await plain(outcomes);
    await pointAt(workspace, overlay);
    await prune(workspace, overlay);
    return { at, mode, modules, patches: outcomes };
  } catch (error) {
    // Whatever went wrong, the boot runs on the image's packages.
    return plain([], `the overlay couldn't be built: ${errorClass(error)}`);
  }
};

if (import.meta.main) {
  const { values } = parseArgs({
    options: {
      workspace: { type: 'string' },
      modules: { type: 'string' },
      off: { type: 'boolean', default: false },
    },
  });
  if (values.workspace === undefined || values.modules === undefined) {
    console.error(
      'usage: bun patches.ts --workspace <dir> --modules <node_modules> [--off]'
    );
    process.exit(78);
  }
  const workspace = values.workspace;
  const booted = await buildOverlay({
    workspace,
    modules: values.modules,
    off: values.off === true,
    now: () => Temporal.Now.instant(),
  });
  const status = join(state({ root: workspace, join }).run(owner), statusFile);
  await mkdir(dirname(status), { recursive: true });
  await writeFile(status, `${JSON.stringify(booted, null, 2)}\n`);
  console.error(
    `${summary(booted.patches)}${booted.problem === undefined ? '' : `; ${booted.problem}`}`
  );
}
