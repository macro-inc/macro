/**
 * Moves a teammate's repository to the thin template: what the teammate does
 * comes from `@macro-inc/teammate`, and the repository keeps only who it is.
 *
 *   bun migrate/thin.ts <repository> [--apply] [--drop-changed] [--diff]
 *       [--json] [--template <dir>] [--ref <branch>]
 *
 * `<repository>` is a clone or a bare repository (the server's own). Without
 * `--apply` nothing changes, not even its object store: it prints what the
 * commit would do. With it, the one "Move to @macro-inc/teammate" commit lands
 * on `--ref` (default: the repository's HEAD branch), only if the branch has
 * not moved since it was read, so a push from the teammate is never lost.
 *
 * Kept: `AGENT.md`'s standing instructions, `agent.json`, `config/`, `state/`,
 * anything the template never had, and the teammate's own capabilities
 * (`behavior/capabilities/<name>` it added move to `capabilities/<name>`).
 * Dropped: every file the old template put there. A dropped file no template
 * version had, or an edited charter, is a loss `--apply` refuses unless
 * `--drop-changed` accepts it. Written: the current template's files, with
 * `package.json` naming this package's version.
 */
import { createHash } from 'node:crypto';
import {
  lstat,
  mkdir,
  mkdtemp,
  readdir,
  readFile,
  rm,
  stat,
} from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, posix, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  type MovedRecord,
  movedPath,
} from '../behavior/capabilities/migration/record.ts';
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
  /** Own capabilities that would not load as they are: dropped, in history. */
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
const knownManifests = new Set(history.manifests);
const charterHeadings = new Set(history.charterHeadings);
const starterTop = new Set(history.topLevel);
const starterCapabilities = new Set(history.capabilities);

/** Never the template's to write, whatever its folder holds. */
const templated = (path: string): boolean =>
  path !== 'agent.json' && !path.startsWith('state/');

/** The template files a migration writes into `entries`. */
const toWrite = (
  template: readonly TemplateFile[],
  entries: ReadonlyMap<string, Entry>
): TemplateFile[] =>
  template.filter(
    (file) =>
      file.path !== 'AGENT.md' &&
      templated(file.path) &&
      !(seeded(file.path) && entries.has(file.path))
  );

/** Template paths a teammate owns: written only where it has none. */
const seeded = (path: string): boolean =>
  path === 'AGENT.md' ||
  path.startsWith('config/') ||
  path.startsWith('capabilities/');

const standingHeading = /^## Standing instructions[ \t]*$/m;
const noneYet = 'None yet.';

const section = (body: string): string =>
  `## Standing instructions\n\n${body.trim() === '' ? noneYet : body.trim()}\n`;

/**
 * `AGENT.md`'s standing instructions. A thin `AGENT.md` is all the owner's,
 * kept whole. A fat one was the charter with the instructions in it: the
 * charter resumes at the first heading after which the text is a template
 * version's; when none is, someone edited the charter.
 */
export const standingOf = (
  text: string
): { standing: string; charterEdited: boolean } | undefined => {
  const heading = standingHeading.exec(text);
  if (heading === null) return undefined;
  const before = text.slice(0, heading.index);
  if (before.trim() === '')
    return { standing: `${text.trim()}\n`, charterEdited: false };
  const rest = text.slice(heading.index + heading[0].length);
  const starts = [
    ...[...rest.matchAll(/^#{1,2} /gm)].map((match) => match.index),
    rest.length,
  ];
  for (const at of starts) {
    const after = rest.slice(at);
    const template = `${before}${section('')}${after === '' ? '' : `\n${after}`}`;
    if (knownBlobs.has(blobId(encoder.encode(template))))
      return { standing: section(rest.slice(0, at)), charterEdited: false };
  }
  // Edited: the charter resumes at the first heading any template's charter
  // had, so the owner's own headings stay theirs.
  const resumes = [...rest.matchAll(/^#{1,2} .*$/gm)].find((match) =>
    charterHeadings.has(match[0].trimEnd())
  );
  return {
    standing: section(rest.slice(0, resumes?.index ?? rest.length)),
    charterEdited: true,
  };
};

const transpiler = new Bun.Transpiler({ loader: 'ts' });

/** A static import or export statement, type-only ones included. */
const statement =
  /^[ \t]*(?:import|export)\b[^'";]*?\bfrom[ \t]*['"]([^'"]+)['"]|^[ \t]*import[ \t]*['"]([^'"]+)['"]/gm;

/**
 * What a moved file imports: what it loads at run time (the transpiler's own
 * scan), plus type-only imports, which the repository's check still needs.
 */
const importsOf = (source: string): string[] => [
  ...new Set([
    ...transpiler.scanImports(source).map((item) => item.path),
    ...[...source.matchAll(statement)].map(
      (match) => match[1] ?? match[2] ?? ''
    ),
  ]),
];

const relative = (specifier: string): boolean =>
  specifier.startsWith('./') || specifier.startsWith('../');

/**
 * Relative imports in a moved capability that reach outside it to a file
 * the new tree won't have (another own capability that moves is fine).
 */
const escapes = (
  path: string,
  specifiers: readonly string[],
  root: string,
  kept: (path: string) => boolean
) =>
  specifiers.filter(relative).filter((specifier) => {
    const target = posix.normalize(posix.join(posix.dirname(path), specifier));
    return (
      !target.startsWith(`${root}/`) &&
      ![target, `${target}.ts`, `${target}.tsx`, `${target}/index.ts`].some(
        kept
      )
    );
  });

/** Why a moved capability won't load as it is, if it won't. */
const toPort = async (
  root: string,
  entries: ReadonlyMap<string, Entry>,
  read: (sha: string) => Promise<Uint8Array>,
  resolves: (specifier: string) => boolean,
  kept: (path: string) => boolean
): Promise<string | undefined> => {
  const index = entries.get(`${root}/index.ts`);
  if (index === undefined || index.type !== 'blob') return 'no index.ts';
  const reasons: string[] = [];
  if (
    !/export\s+const\s+capability\b/.test(decoder.decode(await read(index.sha)))
  )
    reasons.push('index.ts exports no `capability`');
  for (const [path, entry] of entries)
    if (
      path.startsWith(`${root}/`) &&
      entry.type === 'blob' &&
      /\.[cm]?tsx?$/.test(path)
    ) {
      const name = path.slice(root.length + 1);
      let specifiers: string[];
      try {
        specifiers = importsOf(decoder.decode(await read(entry.sha)));
      } catch {
        reasons.push(`${name} does not parse`);
        continue;
      }
      const outside = escapes(path, specifiers, root, kept);
      if (outside.length > 0)
        reasons.push(`${name} imports ${outside.join(', ')}`);
      const missing = specifiers.filter(
        (specifier) =>
          !relative(specifier) &&
          !specifier.startsWith('/') &&
          !resolves(specifier)
      );
      if (missing.length > 0)
        reasons.push(
          `${name} imports ${missing.join(', ')}, which the runtime lacks`
        );
    }
  return reasons.length > 0 ? reasons.join('; ') : undefined;
};

export const plan = async (
  tree: readonly Entry[],
  read: (sha: string) => Promise<Uint8Array>,
  template: readonly TemplateFile[],
  version: string,
  /** The commit being moved, named in the record the teammate reads. */
  from: string,
  /** Whether the runtime resolves a package an own capability imports. */
  resolves: (specifier: string) => boolean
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

  // A repository already moved names its teammate version in package.json.
  const repinned = async (sha: string): Promise<boolean> =>
    knownManifests.has(manifestId(await read(sha)));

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
      const root = `capabilities/${own[1]}/`;
      if (tree.some((other) => other.path.startsWith(root)))
        problems.push({ path, reason: `${root} exists already` });
      entries.set(to, { ...entry, path: to });
      moved.push({ from: path, to });
      ownRoots.add(`capabilities/${own[1]}`);
      continue;
    }
    const top = path.split('/')[0] ?? '';
    if (starterTop.has(top)) {
      dropped.push(path);
      if (
        !knownBlobs.has(entry.sha) &&
        !(path === 'package.json' && (await repinned(entry.sha)))
      )
        changed.push(path);
      continue;
    }
    entries.set(path, entry);
    kept.push(path);
  }

  // One that would not load would fail every boot: it stays in history.
  // Until none changes: one importing a capability set aside is set aside.
  const aside = (path: string) =>
    porting.some((item) => path.startsWith(`${item.path}/`));
  const retained = (path: string) => entries.has(path) && !aside(path);
  for (let changing = true; changing; ) {
    changing = false;
    for (const root of ownRoots) {
      if (porting.some((item) => item.path === root)) continue;
      const reason = await toPort(root, entries, read, resolves, retained);
      if (reason === undefined) continue;
      porting.push({ path: root, reason });
      changing = true;
    }
  }
  const unported = (move: { readonly to: string }) =>
    porting.some((item) => move.to.startsWith(`${item.path}/`));
  for (const move of moved.filter(unported)) {
    entries.delete(move.to);
    dropped.push(move.from);
    changed.push(move.from);
  }
  moved.splice(0, moved.length, ...moved.filter((move) => !unported(move)));

  for (const file of toWrite(template, entries)) {
    const content =
      file.path === 'package.json'
        ? pinned(file.content, version)
        : file.content;
    add(file.path, file.mode, content);
    written.push(file.path);
  }
  add('AGENT.md', '100644', encoder.encode(standing));
  // A file the template writes back unchanged was neither dropped nor lost.
  const before = new Map(tree.map((entry) => [entry.path, entry.sha]));
  const same = (path: string) => entries.get(path)?.sha === before.get(path);
  dropped.splice(0, dropped.length, ...dropped.filter((path) => !same(path)));
  changed.splice(0, changed.length, ...changed.filter((path) => !same(path)));
  // What was left out, for the teammate to tell its owner and itself.
  if (dropped.length > 0 || charterEdited) {
    const unloadable = porting.map((item) => item.path);
    const record: MovedRecord = {
      from,
      version,
      dropped: [
        ...(charterEdited ? ['AGENT.md'] : []),
        ...changed.filter(
          (path) =>
            !unloadable.some((root) => path.startsWith(`behavior/${root}/`))
        ),
      ],
      unloadable: unloadable.map((root) => root.slice('capabilities/'.length)),
    };
    add(
      movedPath,
      '100644',
      encoder.encode(`${JSON.stringify(record, null, 2)}\n`)
    );
  }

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

/** A `package.json` whatever teammate version it names (none if not JSON). */
export const manifestId = (content: Uint8Array): string => {
  try {
    return blobId(pinned(content, ''));
  } catch {
    return '';
  }
};

/** What `agent_git` seeds from the template (`crates/agent_git/build.rs`). */
const skipped = (name: string): boolean =>
  ['node_modules', '.worktrees', '.direnv', 'biome.jsonc'].includes(name) ||
  name.startsWith('.scripts');

/** The template's files: the tracked ones in a checkout, else all of them. */
export const readTemplate = async (root: string): Promise<TemplateFile[]> => {
  const files = await templateFiles(root);
  // A template without these would strip a teammate of its runtime.
  for (const needed of ['cli.ts', 'package.json'])
    if (!files.some((file) => file.path === needed))
      throw new Error(`no ${needed} in the template at ${root}`);
  return files;
};

const templateFiles = async (root: string): Promise<TemplateFile[]> => {
  const tracked = await trackedFiles(root);
  if (tracked !== undefined) {
    const files: TemplateFile[] = [];
    for (const path of tracked) {
      if (path.split('/').some(skipped)) continue;
      files.push(await templateFile(root, path));
    }
    return files;
  }
  const files: TemplateFile[] = [];
  const walk = async (relative: string) => {
    for (const name of (await readdir(join(root, relative))).sort()) {
      if (skipped(name)) continue;
      const path = relative === '' ? name : `${relative}/${name}`;
      const full = join(root, path);
      if ((await stat(full)).isDirectory()) await walk(path);
      else files.push(await templateFile(root, path));
    }
  };
  await walk('');
  return files;
};

// Symlinks (CLAUDE.md) are seeded as their target's contents.
const templateFile = async (
  root: string,
  path: string
): Promise<TemplateFile> => {
  const full = join(root, path);
  return {
    path,
    mode: (await stat(full)).mode & 0o100 ? '100755' : '100644',
    content: new Uint8Array(await readFile(full)),
  };
};

/** Paths git tracks under `root`, or undefined outside a checkout. */
const trackedFiles = async (root: string): Promise<string[] | undefined> => {
  const child = Bun.spawn(['git', '-C', root, 'ls-files', '-z', '--', '.'], {
    stdout: 'pipe',
    stderr: 'ignore',
  });
  const [out, code] = await Promise.all([
    new Response(child.stdout).text(),
    child.exited,
  ]);
  const paths = out
    .split('\0')
    .filter((path) => path !== '')
    .sort();
  // Outside a checkout, or in one that doesn't track the template.
  return code !== 0 || paths.length === 0 ? undefined : paths;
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
  /** What stops `--apply`: the plan's problems, and losses not accepted. */
  readonly blockers: readonly Problem[];
  readonly stat: string;
  readonly diff: string;
};

export const migrate = async (options: {
  readonly repository: string;
  readonly template: string;
  readonly version?: string;
  readonly ref?: string;
  readonly apply?: boolean;
  /** Apply even though changed files or charter edits are lost. */
  readonly dropChanged?: boolean;
}): Promise<Outcome> => {
  const repositoryGit = gitIn(options.repository);
  const bare =
    (await repositoryGit(['rev-parse', '--is-bare-repository'])).trim() ===
    'true';
  const ref =
    options.ref === undefined
      ? (await repositoryGit(['symbolic-ref', 'HEAD'])).trim()
      : (
          await repositoryGit([
            'rev-parse',
            '--symbolic-full-name',
            options.ref,
          ])
        ).trim();
  if (!ref.startsWith('refs/heads/'))
    throw new Error(`${options.ref ?? 'HEAD'} is not a branch`);
  // A dry run writes its objects beside the repository's, never into it.
  const objects = resolve(
    options.repository,
    (await repositoryGit(['rev-parse', '--git-path', 'objects'])).trim()
  );
  const scratch = await mkdtemp(join(tmpdir(), 'teammate-thin-'));
  const git: Git = options.apply
    ? repositoryGit
    : (args, more = {}) =>
        repositoryGit(args, {
          ...more,
          env: {
            ...more.env,
            GIT_OBJECT_DIRECTORY: join(scratch, 'objects'),
            GIT_ALTERNATE_OBJECT_DIRECTORIES: objects,
          },
        });
  try {
    if (!options.apply)
      await mkdir(join(scratch, 'objects', 'info'), { recursive: true });
    return await migrateWith(git, bare, ref, scratch, options);
  } finally {
    await rm(scratch, { recursive: true, force: true });
  }
};

const migrateWith = async (
  git: Git,
  bare: boolean,
  ref: string,
  scratch: string,
  options: Parameters<typeof migrate>[0]
): Promise<Outcome> => {
  const from = (await git(['rev-parse', '--verify', `${ref}^{commit}`])).trim();
  const tree = (await git(['ls-tree', '-r', '-z', '--full-tree', from]))
    .split('\0')
    .filter((record) => record !== '')
    .map((record): Entry => {
      const tab = record.indexOf('\t');
      const meta = record.slice(0, tab);
      const path = record.slice(tab + 1);
      const [mode = '', type = '', sha = ''] = meta.split(' ');
      return { mode, type, sha, path };
    });
  const read = async (sha: string) => {
    const child = Bun.spawn(
      ['git', '-C', options.repository, 'cat-file', 'blob', sha],
      { stdout: 'pipe', stderr: 'ignore' }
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
    options.version ?? teammatePackage.version,
    from,
    (specifier) => {
      try {
        Bun.resolveSync(specifier, resolve(options.template));
        return true;
      } catch {
        return false;
      }
    }
  );

  const blockers = [
    ...migration.problems,
    ...(options.dropChanged
      ? []
      : [
          ...migration.changed.map((path) => ({
            path,
            reason: 'changed from every template version; lost',
          })),
          ...(migration.charterEdited
            ? [{ path: 'AGENT.md', reason: 'charter edits lost' }]
            : []),
        ]),
  ];
  for (const content of migration.blobs.values())
    await git(['hash-object', '-w', '--stdin'], { input: content });
  {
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
        blockers,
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
    const outcome = {
      ref,
      from,
      commit,
      plan: migration,
      blockers,
      stat,
      diff,
    };
    if (!options.apply) return { ...outcome, applied: false };
    if (blockers.length > 0)
      throw new Error(
        `not applied (--drop-changed accepts losses): ${blockers.map((problem) => `${problem.path}: ${problem.reason}`).join('; ')}`
      );
    if (bare) await git(['update-ref', ref, commit, from]);
    else {
      const head = (await git(['symbolic-ref', 'HEAD'])).trim();
      if (head !== ref)
        throw new Error(`not applied: ${ref} is not checked out`);
      await git(['merge', '--ff-only', '--quiet', commit]);
    }
    return { ...outcome, applied: true };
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
    ...(migration.changed.length > 0
      ? [
          '',
          'Dropped files that no template version had; each is in the parent',
          'commit (git show HEAD^:<path>):',
          ...migration.changed.map((path) => `- ${path}`),
        ]
      : []),
    ...(migration.charterEdited
      ? [
          '',
          "AGENT.md's charter had been edited: only its standing instructions",
          'are kept, and the rest is in the parent commit (git show HEAD^:AGENT.md).',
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
      'Own capabilities that would not load, so not moved (they stay in history):',
      ...migration.porting.map((item) => `  ${item.path}: ${item.reason}`)
    );
  if (outcome.blockers.length > 0)
    lines.push(
      '',
      'Blocks --apply (pass --drop-changed to accept the losses):',
      ...outcome.blockers.map((item) => `  ${item.path}: ${item.reason}`)
    );
  lines.push('', outcome.stat.trimEnd());
  return lines.join('\n');
};

const usage =
  'usage: bun migrate/thin.ts <repository> [--apply] [--drop-changed] [--diff] [--json] [--template <dir>] [--ref <branch>]';

if (import.meta.main) {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    strict: true,
    options: {
      apply: { type: 'boolean' },
      'drop-changed': { type: 'boolean' },
      diff: { type: 'boolean' },
      json: { type: 'boolean' },
      template: { type: 'string' },
      ref: { type: 'string' },
    },
  });
  const [repository, ...extra] = positionals;
  if (repository === undefined || extra.length > 0) {
    console.error(usage);
    process.exit(2);
  }
  const template =
    values.template ?? join(import.meta.dir, '..', '..', 'starter-agent');
  if (!(await lstat(template).catch(() => undefined))?.isDirectory()) {
    console.error(`no template at ${template}; pass --template`);
    process.exit(2);
  }
  const outcome = await migrate({
    repository,
    template,
    ref: values.ref,
    apply: values.apply,
    dropChanged: values['drop-changed'],
  });
  if (values.json)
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
    if (values.diff) console.log(`\n${outcome.diff}`);
  }
}
