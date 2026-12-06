/**
 * How a boot lays a teammate's patches over the image's packages: whether a
 * patch may be applied, and what became of it. The IO is `patches.ts` at
 * the package's root, which the launcher runs before the agent starts; this
 * is the part that decides.
 *
 * The workspace's `node_modules` is a link: to the image's packages when no
 * patch applies, else to a built directory of links to them, each patched
 * package a copy with its patch applied. Bun follows a link to the real
 * path unless `NODE_PRESERVE_SYMLINKS=1`, so the launcher sets it: then an
 * unpatched package that imports a patched one finds the copy, and every
 * package is loaded from one path only.
 */
import { maxPatchBytes, refused, sourceExtensions } from './config.ts';
import type { PatchOutcome, PatchRecord, PatchStatus } from './records.ts';

/**
 * A patch as git reads it (`git apply --numstat -z` and `--summary`):
 * never parsed from its text here, so a path is the one git would write.
 */
export type Inspected = {
  /** The paths it changes, relative to the package's root, as git normalizes them. */
  readonly paths: readonly string[];
  /** Whether any change is binary (`-` counts). */
  readonly binary: boolean;
  /** `git apply --summary`: creates, deletes, renames, copies, mode changes. */
  readonly summary: string;
  readonly bytes: number;
};

/** Runs git with these arguments where the patch applies. */
export type PatchGit = (args: readonly string[]) => Promise<{
  readonly ok: boolean;
  readonly out: string;
  readonly err: string;
}>;

/** A patch as git reads it: the paths it would write and what else it does, or why git can't read it. */
export const inspect = async (
  git: PatchGit,
  patch: string,
  bytes: number
): Promise<Inspected | string> => {
  const numstat = await git(['apply', '--numstat', '-z', patch]);
  if (!numstat.ok) return applyError(numstat.err);
  const shown = await git(['apply', '--summary', patch]);
  if (!shown.ok) return applyError(shown.err);
  const records = numstat.out.split('\0').filter((entry) => entry !== '');
  return {
    paths: records.map((entry) => entry.split('\t').at(-1) ?? ''),
    binary: records.some((entry) => entry.startsWith('-\t')),
    summary: shown.out,
    bytes,
  };
};

const isRefused = (name: string, path: string): boolean =>
  (refused[name] ?? []).some((rule) =>
    rule.endsWith('/') ? path.startsWith(rule) : path === rule
  );

const isSource = (path: string): boolean =>
  sourceExtensions.some((extension) => path.endsWith(extension));

/** What a summary line may say: a file made or deleted, plain. Anything else (a rename, a copy, a mode, a link) is refused. */
const plainSummary = /^ (create|delete) mode 100644 \S/;

/**
 * Why a patch may not be applied, or undefined when it may: too large,
 * binary, a rename, copy, mode change or link, a non-source file, or a path
 * no patch may change. The reason names the rule, never the patch's text.
 */
export const refusal = (
  name: string,
  { paths, binary, summary, bytes }: Inspected
): string | undefined => {
  if (bytes > maxPatchBytes) return `larger than ${maxPatchBytes / 1000} KB`;
  if (binary) return 'changes a binary file';
  if (paths.length === 0) return 'changes no file';
  const unusual = summary
    .split('\n')
    .filter((line) => line.trim() !== '')
    .some((line) => !plainSummary.test(line));
  if (unusual) return 'renames, copies, links or changes modes';
  const outside = paths.find(
    (path) => path.startsWith('/') || path.split('/').includes('..')
  );
  if (outside !== undefined) return 'reaches outside its package';
  const native = paths.find((path) => !isSource(path));
  if (native !== undefined)
    return `changes ${native}, which isn't TS or JS source`;
  const manifest = paths.find((path) =>
    /(^|\/)(package\.json|tsconfig[^/]*\.json)$/.test(path)
  );
  if (manifest !== undefined)
    return `changes ${manifest}, which no patch may change`;
  const guarded = paths.find((path) => isRefused(name, path));
  if (guarded !== undefined)
    return `changes ${guarded}, which no patch may change`;
  return undefined;
};

/** What became of a patch that was tried, from whether it applies forward and in reverse. */
export const triedStatus = ({
  record,
  installed,
  forward,
  reverse,
}: {
  readonly record: PatchRecord;
  readonly installed: string;
  readonly forward: boolean;
  readonly reverse: boolean;
}): PatchStatus => {
  if (forward)
    return installed === record.version ? 'applied' : 'applied-rebased';
  return reverse ? 'upstreamed' : 'failed';
};

/** Whether a status means the package runs patched. */
export const patched = (status: PatchStatus): boolean =>
  status === 'applied' || status === 'applied-rebased';

/**
 * Why `git apply` refused, as a class of our own from its first line: never
 * the patch's text or a path from it.
 */
export const applyError = (stderr: string): string => {
  const first = stderr.trim().split('\n')[0] ?? '';
  if (/does not apply|patch failed/.test(first)) return 'does not apply';
  if (/corrupt patch|unrecognized input|No valid patches/.test(first))
    return 'corrupt patch';
  if (/already exists/.test(first)) return 'a file it creates already exists';
  if (/does not exist|No such file/.test(first))
    return 'a file it changes is missing';
  return 'git apply failed';
};

/** An outcome for a patch, with the installed version when there is one. */
export const outcome = (
  record: PatchRecord,
  status: PatchStatus,
  installed: string | undefined,
  reason?: string
): PatchOutcome => ({
  package: record.package,
  version: record.version,
  ...(installed === undefined ? {} : { installed }),
  status,
  ...(reason === undefined ? {} : { reason }),
});

/** One line per patch for the launcher's log: package, version and status. */
export const summary = (outcomes: readonly PatchOutcome[]): string =>
  outcomes.length === 0
    ? 'patches: none'
    : `patches: ${outcomes
        .map(
          ({ package: name, version, status }) => `${name}@${version} ${status}`
        )
        .join(', ')}`;
