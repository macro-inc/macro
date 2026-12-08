/**
 * How a patch is written: a package copied for editing, its diff recorded
 * on a branch of main for `land`, or removed the same way. Over ports, so
 * it runs in a test against real repositories.
 */
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { Disk } from '../../context/disk.ts';
import { output, type Shell } from '../../context/shell.ts';
import type { Repository } from '../heartbeat/repository.ts';
import { recordsFile } from './config.ts';
import { inspect, refusal } from './overlay.ts';
import {
  type BootPatches,
  type PatchOutcome,
  type PatchRecord,
  PatchRecords,
  packageName,
  patchFile,
  PatchRecord as Record,
} from './records.ts';

export type Ports = {
  /** The agent's repository. */
  readonly root: string;
  /** Where worktrees go, inside it: `.worktrees`. */
  readonly worktrees: string;
  readonly join: (...parts: readonly string[]) => string;
  readonly disk: Pick<Disk, 'read' | 'write' | 'exists' | 'remove'>;
  readonly shell: Pick<Shell, 'run'>;
  readonly identity: { readonly name: string; readonly email: string };
  readonly now: () => Temporal.Instant;
  readonly repository: Pick<Repository, 'git' | 'main'>;
  /** `patches/` in the live checkout. */
  readonly patchesDirectory: string;
  readonly records: () => Promise<readonly PatchRecord[]>;
  readonly booted: () => Promise<BootPatches | undefined>;
};

const Prepared = Record.omit({ created: true });

/**
 * A package name as a directory or branch name: `@macro-inc/teammate` →
 * `macro-inc+teammate`. npm names have no `+`, so two never share one.
 */
const slug = (name: string): string => name.replace(/^@/, '').replace('/', '+');

/** Where a package is prepared for patching: `.worktrees/patch-<package>/`. */
const preparedOf = ({ root, worktrees, join }: Ports, name: string) => {
  const directory = join(root, worktrees, `patch-${slug(name)}`);
  return {
    directory,
    copy: join(directory, 'package'),
    meta: join(directory, 'patch.json'),
  };
};

/** git on a prepared copy: a repository of its own, no hooks, as the agent. */
const copyGit = (ports: Ports, copy: string, args: readonly string[]) =>
  output(
    ports.shell,
    [
      'git',
      '-c',
      'core.hooksPath=/dev/null',
      '-c',
      'commit.gpgsign=false',
      '-C',
      copy,
      ...args,
    ],
    {
      env: {
        GIT_AUTHOR_NAME: ports.identity.name,
        GIT_AUTHOR_EMAIL: ports.identity.email,
        GIT_COMMITTER_NAME: ports.identity.name,
        GIT_COMMITTER_EMAIL: ports.identity.email,
      },
    }
  );

export type Listed = PatchRecord &
  Partial<Pick<PatchOutcome, 'status' | 'installed' | 'reason'>>;

export const listPatches = async (ports: Ports): Promise<readonly Listed[]> => {
  const booted = await ports.booted();
  return (await ports.records()).map((record) => {
    const seen = booted?.patches.find(
      ({ package: name }) => name === record.package
    );
    if (seen === undefined) return record;
    return {
      ...record,
      status: seen.status,
      ...(seen.installed === undefined ? {} : { installed: seen.installed }),
      ...(seen.reason === undefined ? {} : { reason: seen.reason }),
    };
  });
};

/** The package's name, checked before it reaches a path. */
const named = (name: string): string => packageName.parse(name);

export const patchLibrary = async (
  ports: Ports,
  input: {
    readonly package: string;
    readonly why: string;
    readonly source?: string;
  }
): Promise<{
  readonly directory: string;
  readonly version: string;
  /** Your existing patch to it: applied in the copy, or not, when it no longer fits this version. */
  readonly existing?: 'applied' | 'not-applied';
}> => {
  const name = named(input.package);
  const booted = await ports.booted();
  if (booted === undefined)
    throw new Error(
      "no patches on this boot: your computer's launcher doesn't lay patches yet; ask your owner for a new image"
    );
  const prepared = preparedOf(ports, name);
  if (await ports.disk.exists(prepared.directory))
    throw new Error(
      `${name} is already prepared in ${prepared.copy}: edit it and run recordPatch, or delete that directory to start over`
    );
  const located = await ports.shell.run([
    'realpath',
    '-e',
    ports.join(booted.modules, name),
  ]);
  const installed = located.stdout.trim();
  if (located.code !== 0 || installed === '')
    throw new Error(`${name} isn't installed`);
  const version = z
    .object({ version: z.string().min(1) })
    .parse(
      JSON.parse(
        (await ports.disk.read(ports.join(installed, 'package.json'))) ?? '{}'
      )
    ).version;
  const record = Prepared.parse({
    package: name,
    version,
    why: input.why.trim(),
    ...(input.source === undefined ? {} : { source: input.source }),
  });
  try {
    await output(ports.shell, ['mkdir', '-p', prepared.directory]);
    await output(ports.shell, ['cp', '-R', installed, prepared.copy]);
    await output(ports.shell, ['chmod', '-R', 'u+w', prepared.copy]);
    await copyGit(ports, prepared.copy, ['init', '-q']);
    await copyGit(ports, prepared.copy, ['add', '-A']);
    await copyGit(ports, prepared.copy, [
      'commit',
      '-qm',
      `${name}@${version} as installed`,
    ]);
    await ports.disk.write(
      prepared.meta,
      `${JSON.stringify(record, null, 2)}\n`
    );
  } catch (error) {
    // Half a preparation is none: the next patchLibrary starts clean.
    await ports.shell.run(['rm', '-rf', prepared.directory]);
    throw error;
  }
  // An existing patch is where this one starts: applied, not committed.
  const existing = (await ports.records()).find(
    ({ package: other }) => other === name
  );
  if (existing === undefined) return { directory: prepared.copy, version };
  const applied = await ports.shell.run([
    'git',
    '-C',
    prepared.copy,
    'apply',
    ports.join(
      ports.patchesDirectory,
      patchFile(existing.package, existing.version)
    ),
  ]);
  return {
    directory: prepared.copy,
    version,
    existing: applied.code === 0 ? 'applied' : 'not-applied',
  };
};

/** A branch of main with `change` committed, made in a worktree that is gone again after. */
const onBranch = async (
  ports: Ports,
  name: string,
  message: string,
  change: (worktree: string) => Promise<void>
): Promise<string> => {
  const { git, main } = ports.repository;
  const stamp = isoText(ports.now()).replace(/[-:]/g, '').replace(/\..*$/, '');
  const unique = `${stamp}-${crypto.randomUUID().slice(0, 8)}`;
  const branch = `patch/${slug(name)}-${unique}`;
  const worktree = ports.join(ports.root, ports.worktrees, `branch-${unique}`);
  const added = await git([
    'worktree',
    'add',
    '-q',
    '-b',
    branch,
    worktree,
    main,
  ]);
  if (added.code !== 0)
    throw new Error(
      `can't make ${branch}: ${added.stderr.trim().split('\n')[0] ?? ''}`
    );
  try {
    await change(worktree);
    await git(['add', '-A', '--', 'patches'], { cwd: worktree });
    const committed = await git(
      ['-c', 'commit.gpgsign=false', 'commit', '-qm', message],
      { cwd: worktree }
    );
    if (committed.code !== 0)
      throw new Error(
        `can't commit ${branch}: ${(committed.stderr || committed.stdout).trim().split('\n')[0] ?? ''}`
      );
    return branch;
  } catch (error) {
    // A branch that didn't get its commit is no branch to land.
    await git(['worktree', 'remove', '--force', worktree]);
    await git(['branch', '-D', branch]);
    throw error;
  } finally {
    await git(['worktree', 'remove', '--force', worktree]);
  }
};

/** A branch's `patches/` with `record` (and no older file) for its package, or none: from the branch's own records. */
const withRecord = async (
  ports: Ports,
  worktree: string,
  name: string,
  record: PatchRecord | undefined
): Promise<void> => {
  const directory = ports.join(worktree, 'patches');
  const text = await ports.disk.read(ports.join(directory, recordsFile));
  const all =
    text === undefined ? [] : PatchRecords.parse(JSON.parse(text)).patches;
  const others = all.filter(({ package: other }) => other !== name);
  for (const old of all)
    if (old.package === name)
      await ports.disk.remove(
        ports.join(directory, patchFile(old.package, old.version))
      );
  await ports.disk.write(
    ports.join(directory, recordsFile),
    `${JSON.stringify({ patches: record === undefined ? others : [...others, record] }, null, 2)}\n`
  );
};

export const recordPatch = async (
  ports: Ports,
  input: { readonly package: string }
): Promise<{ readonly branch: string; readonly file: string }> => {
  const name = named(input.package);
  const prepared = preparedOf(ports, name);
  const text = await ports.disk.read(prepared.meta);
  if (text === undefined)
    throw new Error(
      `${name} isn't prepared: run patchLibrary first, then edit its copy`
    );
  const meta = Prepared.parse(JSON.parse(text));
  if (meta.package !== name)
    throw new Error(`${prepared.copy} holds ${meta.package}, not ${name}`);
  await copyGit(ports, prepared.copy, ['add', '-A']);
  const diff = await copyGit(ports, prepared.copy, [
    'diff',
    '--cached',
    '--no-color',
    '--no-renames',
    '--src-prefix=a/',
    '--dst-prefix=b/',
  ]);
  if (diff.trim() === '')
    throw new Error(`nothing changed in ${prepared.copy}`);
  const candidate = ports.join(prepared.directory, 'candidate.patch');
  await ports.disk.write(candidate, diff);
  const inspected = await inspect(
    async (args) => {
      const ran = await ports.shell.run(['git', '-C', prepared.copy, ...args]);
      return { ok: ran.code === 0, out: ran.stdout, err: ran.stderr };
    },
    candidate,
    new TextEncoder().encode(diff).length
  );
  const refused =
    typeof inspected === 'string'
      ? inspected
      : refusal(meta.package, inspected);
  if (refused !== undefined)
    throw new Error(`the patch is refused: ${refused}`);
  const file = patchFile(meta.package, meta.version);
  const record: PatchRecord = { ...meta, created: isoText(ports.now()) };
  const branch = await onBranch(
    ports,
    meta.package,
    `fix(patches): patch ${meta.package} ${meta.version}: ${meta.why}`,
    async (worktree) => {
      await withRecord(ports, worktree, meta.package, record);
      await ports.disk.write(ports.join(worktree, 'patches', file), diff);
    }
  );
  await output(ports.shell, ['rm', '-rf', prepared.directory]);
  return { branch, file: `patches/${file}` };
};

export const removePatch = async (
  ports: Ports,
  input: { readonly package: string }
): Promise<{ readonly branch: string }> => {
  const name = named(input.package);
  const record = (await ports.records()).find(
    ({ package: other }) => other === name
  );
  if (record === undefined) throw new Error(`you have no patch to ${name}`);
  const branch = await onBranch(
    ports,
    name,
    `chore(patches): remove the patch to ${name} ${record.version}`,
    (worktree) => withRecord(ports, worktree, name, undefined)
  );
  return { branch };
};
