/**
 * Moves a teammate's repository to the thin template: what the teammate does
 * comes from `@macro-inc/teammate`, and the repository keeps only who it is.
 *
 *   bun migrate/thin.ts <repository> [--apply] [--diff] [--json]
 *       [--template <dir>] [--ref <ref>]
 *
 * `<repository>` is a clone or a bare repository (the server's own). Without
 * `--apply` nothing changes: it prints what the commit would do. With it, the
 * one "Move to @macro-inc/teammate" commit lands on `--ref` (default `main` in
 * a bare repository, the checked-out branch in a clone), only if the ref has
 * not moved since it was read, so a push from the teammate is never lost.
 *
 * Kept: `AGENT.md`'s standing instructions, `agent.json`, `config/`, `state/`,
 * anything the template never had, and the teammate's own capabilities
 * (`behavior/capabilities/<name>` it added move to `capabilities/<name>`).
 * Dropped: every file the old template put there. Written: the current
 * template's files, with `package.json` naming this package's version.
 */
import { createHash } from 'node:crypto';
import { lstat, mkdtemp, readdir, readFile, rm, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, posix } from 'node:path';
import teammatePackage from '../package.json' with { type: 'json' };
import history from './starter-history.json' with { type: 'json' };

export type Entry = {
  readonly mode: string;
  readonly type: string;
  readonly sha: string;
  readonly path: string;
};

export type TemplateFile = {
  readonly path: string;
  readonly mode: string;
  readonly content: Uint8Array;
};

export type Problem = { readonly path: string; readonly reason: string };

export type Plan = {
  /** The new tree, and the contents of every blob it adds. */
  readonly entries: readonly Entry[];
  readonly blobs: ReadonlyMap<string, Uint8Array>;
  readonly kept: readonly string[];
  readonly dropped: readonly string[];
  /** Dropped files no template version had: someone changed them. */
  readonly changed: readonly string[];
  readonly moved: readonly { readonly from: string; readonly to: string }[];
  readonly written: readonly string[];
  readonly standing: string;
  /** `AGENT.md` text outside the standing instructions that someone changed. */
  readonly charterEdited: boolean;
  /** Moved capabilities that need porting before they load. */
  readonly porting: readonly Problem[];
  /** Anything that stops `--apply`: a person decides. */
  readonly problems: readonly Problem[];
};

const decoder = new TextDecoder();
const encoder = new TextEncoder();

export const blobId = (content: Uint8Array): string =>
  createHash('sha1')
    .update(`blob ${content.byteLength}\0`)
    .update(content)
    .digest('hex');

const knownBlobs = new Set(history.blobs);
const starterTop = new Set(history.topLevel);
const starterCapabilities = new Set(history.capabilities);

/** Template paths a teammate owns: written only where it has none. */
const seeded = (path: string): boolean =>
  path === 'AGENT.md' ||
  path.startsWith('config/') ||
  path.startsWith('capabilities/');

const standingHeading = /^## Standing instructions[ \t]*$/m;
const noneYet = 'None yet.';

/**
 * `AGENT.md`'s standing instructions, and whether the rest of it is a
 * template's (once the whole charter, now nothing).
 */
export const standingOf = (
  text: string
): { standing: string; charterEdited: boolean } | undefined => {
  const heading = standingHeading.exec(text);
  if (heading === null) return undefined;
  const before = text.slice(0, heading.index);
  const rest = text.slice(heading.index + heading[0].length);
  const next = /^#{1,2} /m.exec(rest);
  const body = (next === null ? rest : rest.slice(0, next.index)).trim();
  const after = next === null ? '' : rest.slice(next.index);
  const template = `${before}## Standing instructions\n\n${noneYet}\n${after === '' ? '' : `\n${after}`}`;
  return {
    standing: `## Standing instructions\n\n${body === '' ? noneYet : body}\n`,
    charterEdited:
      (before !== '' || after !== '') &&
      !knownBlobs.has(blobId(encoder.encode(template))),
  };
};

/** Relative imports in a moved capability that reach outside it. */
const escapes = (path: string, source: string, root: string): string[] =>
  [...source.matchAll(/(?:from|import)\s*\(?\s*['"](\.{1,2}\/[^'"]*)['"]/g)]
    .map((match) => match[1] ?? '')
    .filter(
      (specifier) =>
        !posix
          .normalize(posix.join(posix.dirname(path), specifier))
          .startsWith(`${root}/`)
    );

/** Why a moved capability won't load as it is, if it won't. */
const toPort = async (
  root: string,
  entries: ReadonlyMap<string, Entry>,
  read: (sha: string) => Promise<Uint8Array>
): Promise<string | undefined> => {
  const index = entries.get(`${root}/index.ts`);
  if (index === undefined) return 'no index.ts';
  const reasons: string[] = [];
  if (
    !/export\s+const\s+capability\b/.test(decoder.decode(await read(index.sha)))
  )
    reasons.push('index.ts exports no `capability`');
  for (const [path, entry] of entries)
    if (path.startsWith(`${root}/`) && /\.[cm]?tsx?$/.test(path)) {
      const outside = escapes(
        path,
        decoder.decode(await read(entry.sha)),
        root
      );
      if (outside.length > 0)
        reasons.push(
          `${path.slice(root.length + 1)} imports ${outside.join(', ')}`
        );
    }
  return reasons.length > 0 ? reasons.join('; ') : undefined;
};

export const plan = async (
  tree: readonly Entry[],
  read: (sha: string) => Promise<Uint8Array>,
  template: readonly TemplateFile[],
  version: string
): Promise<Plan> => {
  const entries = new Map<string, Entry>();
  const blobs = new Map<string, Uint8Array>();
  const kept: string[] = [];
  const dropped: string[] = [];
  const changed: string[] = [];
  const moved: { from: string; to: string }[] = [];
  const written: string[] = [];
  const porting: Problem[] = [];
  const problems: Problem[] = [];
  const add = (path: string, mode: string, content: Uint8Array) => {
    const sha = blobId(content);
    blobs.set(sha, content);
    entries.set(path, { mode, type: 'blob', sha, path });
  };

  let standing = `## Standing instructions\n\n${noneYet}\n`;
  let charterEdited = false;
  const ownRoots = new Set<string>();

  for (const entry of tree) {
    const { path } = entry;
    if (path === 'AGENT.md') {
      const found = standingOf(decoder.decode(await read(entry.sha)));
      if (found !== undefined) {
        standing = found.standing;
        charterEdited = found.charterEdited;
      } else if (!knownBlobs.has(entry.sha))
        problems.push({
          path,
          reason: 'no "## Standing instructions" section to keep',
        });
      continue;
    }
    const own = /^behavior\/capabilities\/([^/]+)\/(.+)$/.exec(path);
    if (own !== null && !starterCapabilities.has(own[1] ?? '')) {
      const to = `capabilities/${own[1]}/${own[2]}`;
      if (tree.some((other) => other.path === to))
        problems.push({ path, reason: `${to} exists already` });
      entries.set(to, { ...entry, path: to });
      moved.push({ from: path, to });
      ownRoots.add(`capabilities/${own[1]}`);
      continue;
    }
    const top = path.split('/')[0] ?? '';
    if (starterTop.has(top)) {
      dropped.push(path);
      if (!knownBlobs.has(entry.sha)) changed.push(path);
      continue;
    }
    entries.set(path, entry);
    kept.push(path);
  }

  for (const root of ownRoots) {
    const reason = await toPort(root, entries, read);
    if (reason !== undefined) porting.push({ path: root, reason });
  }

  for (const file of template) {
    if (file.path === 'AGENT.md') continue;
    if (seeded(file.path) && entries.has(file.path)) continue;
    const content =
      file.path === 'package.json'
        ? pinned(file.content, version)
        : file.content;
    add(file.path, file.mode, content);
    written.push(file.path);
  }
  add('AGENT.md', '100644', encoder.encode(standing));

  return {
    entries: [...entries.values()].sort((a, b) => (a.path < b.path ? -1 : 1)),
    blobs,
    kept,
    dropped,
    changed,
    moved,
    written,
    standing,
    charterEdited,
    porting,
    problems,
  };
};

/** The template's `package.json`, naming the teammate version it runs on. */
const pinned = (content: Uint8Array, version: string): Uint8Array => {
  const manifest: Record<string, unknown> = JSON.parse(decoder.decode(content));
  return encoder.encode(
    `${JSON.stringify({ ...manifest, teammate: version }, null, 2)}\n`
  );
};

/** What `agent_git` seeds from the template (`crates/agent_git/build.rs`). */
const skipped = (name: string): boolean =>
  ['node_modules', '.worktrees', '.direnv', 'biome.jsonc'].includes(name) ||
  name.startsWith('.scripts');

export const readTemplate = async (root: string): Promise<TemplateFile[]> => {
  const files: TemplateFile[] = [];
  const walk = async (relative: string) => {
    for (const name of (await readdir(join(root, relative))).sort()) {
      if (skipped(name)) continue;
      const path = relative === '' ? name : `${relative}/${name}`;
      const full = join(root, path);
      // Symlinks (CLAUDE.md) are seeded as their target's contents.
      const info = await stat(full);
      if (info.isDirectory()) await walk(path);
      else
        files.push({
          path,
          mode: info.mode & 0o100 ? '100755' : '100644',
          content: new Uint8Array(await readFile(full)),
        });
    }
  };
  await walk('');
  return files;
};

type Git = (
  args: readonly string[],
  options?: { input?: string | Uint8Array; env?: Record<string, string> }
) => Promise<string>;

const gitIn =
  (repository: string): Git =>
  async (args, options = {}) => {
    const child = Bun.spawn(['git', '-C', repository, ...args], {
      stdin: options.input === undefined ? 'ignore' : new Blob([options.input]),
      stdout: 'pipe',
      stderr: 'pipe',
      env: { ...process.env, ...options.env },
    });
    const [out, error, code] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ]);
    if (code !== 0) throw new Error(`git ${args.join(' ')}: ${error.trim()}`);
    return out;
  };

const author = {
  GIT_AUTHOR_NAME: 'Macro',
  GIT_AUTHOR_EMAIL: 'agents@macro.com',
  GIT_COMMITTER_NAME: 'Macro',
  GIT_COMMITTER_EMAIL: 'agents@macro.com',
};

export type Outcome = {
  readonly ref: string;
  readonly from: string;
  /** The migration commit, or undefined when there is nothing to change. */
  readonly commit: string | undefined;
  readonly applied: boolean;
  readonly plan: Plan;
  readonly stat: string;
  readonly diff: string;
};

export const migrate = async (options: {
  readonly repository: string;
  readonly template: string;
  readonly version?: string;
  readonly ref?: string;
  readonly apply?: boolean;
}): Promise<Outcome> => {
  const git = gitIn(options.repository);
  const bare =
    (await git(['rev-parse', '--is-bare-repository'])).trim() === 'true';
  const ref =
    options.ref ??
    (bare ? 'refs/heads/main' : (await git(['symbolic-ref', 'HEAD'])).trim());
  const from = (await git(['rev-parse', '--verify', `${ref}^{commit}`])).trim();
  const tree = (await git(['ls-tree', '-r', '-z', '--full-tree', from]))
    .split('\0')
    .filter((record) => record !== '')
    .map((record): Entry => {
      const [meta = '', path = ''] = record.split('\t');
      const [mode = '', type = '', sha = ''] = meta.split(' ');
      return { mode, type, sha, path };
    });
  const read = async (sha: string) => {
    const child = Bun.spawn(
      ['git', '-C', options.repository, 'cat-file', 'blob', sha],
      {
        stdout: 'pipe',
      }
    );
    const content = new Uint8Array(
      await new Response(child.stdout).arrayBuffer()
    );
    if ((await child.exited) !== 0)
      throw new Error(`git cat-file blob ${sha} failed`);
    return content;
  };
  const migration = await plan(
    tree,
    read,
    await readTemplate(options.template),
    options.version ?? teammatePackage.version
  );

  for (const content of migration.blobs.values())
    await git(['hash-object', '-w', '--stdin'], { input: content });
  const scratch = await mkdtemp(join(tmpdir(), 'teammate-thin-'));
  try {
    const env = { GIT_INDEX_FILE: join(scratch, 'index') };
    await git(['update-index', '--add', '-z', '--index-info'], {
      input: migration.entries
        .map((entry) => `${entry.mode} ${entry.sha}\t${entry.path}\0`)
        .join(''),
      env,
    });
    const newTree = (await git(['write-tree'], { env })).trim();
    const oldTree = (await git(['rev-parse', `${from}^{tree}`])).trim();
    if (newTree === oldTree)
      return {
        ref,
        from,
        commit: undefined,
        applied: false,
        plan: migration,
        stat: '',
        diff: '',
      };
    const commit = (
      await git(['commit-tree', newTree, '-p', from, '-F', '-'], {
        input: message(migration, options.version ?? teammatePackage.version),
        env: author,
      })
    ).trim();
    const stat = await git(['diff', '--shortstat', from, commit]);
    const diff = await git(['diff', '--stat=100', '--patch', from, commit]);
    if (!options.apply)
      return { ref, from, commit, applied: false, plan: migration, stat, diff };
    if (migration.problems.length > 0)
      throw new Error(
        `not applied: ${migration.problems.map((problem) => `${problem.path}: ${problem.reason}`).join('; ')}`
      );
    if (bare) await git(['update-ref', ref, commit, from]);
    else {
      const head = (await git(['symbolic-ref', 'HEAD'])).trim();
      if (head !== ref)
        throw new Error(`not applied: ${ref} is not checked out`);
      await git(['merge', '--ff-only', '--quiet', commit]);
    }
    return { ref, from, commit, applied: true, plan: migration, stat, diff };
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
};

const message = (migration: Plan, version: string): string =>
  [
    'Move to @macro-inc/teammate',
    '',
    `What this teammate does now comes from @macro-inc/teammate ${version};`,
    'this repository keeps who it is: its standing instructions, settings,',
    'memory and its own capabilities.',
    ...(migration.moved.length > 0
      ? [
          '',
          'Own capabilities moved to capabilities/:',
          ...movedRoots(migration).map((root) => `- ${root}`),
        ]
      : []),
    '',
  ].join('\n');

const movedRoots = (migration: Plan): string[] => [
  ...new Set(
    migration.moved.map((move) => move.to.split('/').slice(0, 2).join('/'))
  ),
];

const counted = (paths: readonly string[]): string => {
  const tops = new Map<string, number>();
  for (const path of paths) {
    const top = path.includes('/') ? `${path.split('/')[0]}/` : path;
    tops.set(top, (tops.get(top) ?? 0) + 1);
  }
  return [...tops]
    .map(([top, count]) => (count > 1 ? `${top} (${count})` : top))
    .join(', ');
};

export const summary = (outcome: Outcome): string => {
  const { plan: migration } = outcome;
  if (outcome.commit === undefined)
    return `${outcome.ref} is already thin: nothing to do.`;
  const lines = [
    `${outcome.applied ? 'Applied' : 'Would commit'} "Move to @macro-inc/teammate" on ${outcome.ref} (${outcome.from.slice(0, 12)} -> ${outcome.commit.slice(0, 12)})`,
    '',
    `keep     ${migration.kept.length} files: ${counted(migration.kept) || 'none'}`,
    `AGENT.md ${migration.standing.endsWith(`${noneYet}\n`) ? 'no standing instructions yet' : `standing instructions kept (${migration.standing.split('\n').length - 3} lines)`}${migration.charterEdited ? '; WARNING: charter text outside them was edited and is dropped (see the diff)' : ''}`,
    `move     ${movedRoots(migration).join(', ') || 'no own capabilities'}`,
    `drop     ${migration.dropped.length} template files: ${counted(migration.dropped)}`,
    `write    ${migration.written.length} template files: ${migration.written.join(', ')}`,
  ];
  if (migration.changed.length > 0)
    lines.push(
      '',
      'Dropped files no template version had (local changes, lost):',
      ...migration.changed.map((path) => `  ${path}`)
    );
  if (migration.porting.length > 0)
    lines.push(
      '',
      'Own capabilities to port before they load:',
      ...migration.porting.map((item) => `  ${item.path}: ${item.reason}`)
    );
  if (migration.problems.length > 0)
    lines.push(
      '',
      'Blocks --apply:',
      ...migration.problems.map((item) => `  ${item.path}: ${item.reason}`)
    );
  lines.push('', outcome.stat.trimEnd());
  return lines.join('\n');
};

if (import.meta.main) {
  const args = process.argv.slice(2);
  const flag = (name: string) => args.includes(name);
  const value = (name: string) => {
    const at = args.indexOf(name);
    return at === -1 ? undefined : args[at + 1];
  };
  const repository = args.find(
    (arg, at) =>
      !arg.startsWith('--') &&
      !['--template', '--ref'].includes(args[at - 1] ?? '')
  );
  if (repository === undefined) {
    console.error(
      'usage: bun migrate/thin.ts <repository> [--apply] [--diff] [--json] [--template <dir>] [--ref <ref>]'
    );
    process.exit(2);
  }
  const template =
    value('--template') ?? join(import.meta.dir, '..', '..', 'starter-agent');
  if (!(await lstat(template).catch(() => undefined))?.isDirectory()) {
    console.error(`no template at ${template}; pass --template`);
    process.exit(2);
  }
  const outcome = await migrate({
    repository,
    template,
    ref: value('--ref'),
    apply: flag('--apply'),
  });
  if (flag('--json'))
    console.log(
      JSON.stringify(
        {
          ...outcome,
          plan: { ...outcome.plan, entries: undefined, blobs: undefined },
        },
        null,
        2
      )
    );
  else {
    console.log(summary(outcome));
    if (flag('--diff')) console.log(`\n${outcome.diff}`);
  }
}
