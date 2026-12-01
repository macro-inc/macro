// The PR check `PR CI` runs when the teammate runtime's inputs change. When
// `.#macro-agent-runtime`'s derivation at HEAD differs from the base's
// (`BASE_REV`), packages/teammate's `version` must be a greater SemVer
// version than the base's, so the Teammate runtime release can publish it
// under a new name. When the template's dependency fields change (the ones
// the guest updater compares, `verify_revision` in
// nix/macro-box/files/agent-runtime-update), the major must go up too:
// agents on the old template can't take the new runtime. Only evaluates the
// derivations; builds nothing.

import { execFileSync } from 'node:child_process';

export const TEAMMATE_PACKAGE = 'packages/teammate/package.json';
export const TEMPLATE_PACKAGE = 'packages/starter-agent/package.json';
export const TEMPLATE_DEPENDENCY_KEYS = [
  'dependencies',
  'devDependencies',
  'optionalDependencies',
  'peerDependencies',
  'workspaces',
  'overrides',
] as const;

const MAX_OUTPUT = 64 * 1024 * 1024;

/// A SemVer 2.0.0 version without build metadata, which would let two
/// releases share a precedence.
export type Version = {
  major: bigint;
  minor: bigint;
  patch: bigint;
  prerelease: string[];
};

const IDENTIFIER = '(?:0|[1-9]\\d*|\\d*[A-Za-z-][0-9A-Za-z-]*)';
const SEMVER = new RegExp(
  `^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)(?:-(${IDENTIFIER}(?:\\.${IDENTIFIER})*))?$`,
);

export function parseVersion(text: unknown): Version | undefined {
  if (typeof text !== 'string') {
    return undefined;
  }
  const match = SEMVER.exec(text);
  if (!match) {
    return undefined;
  }
  return {
    major: BigInt(match[1]),
    minor: BigInt(match[2]),
    patch: BigInt(match[3]),
    prerelease: match[4] ? match[4].split('.') : [],
  };
}

export function formatVersion(version: Version): string {
  const core = `${version.major}.${version.minor}.${version.patch}`;
  return version.prerelease.length > 0 ? `${core}-${version.prerelease.join('.')}` : core;
}

function compareIdentifiers(a: string, b: string): number {
  const numeric = /^\d+$/;
  if (numeric.test(a) && numeric.test(b)) {
    const [x, y] = [BigInt(a), BigInt(b)];
    return x === y ? 0 : x < y ? -1 : 1;
  }
  if (numeric.test(a) !== numeric.test(b)) {
    return numeric.test(a) ? -1 : 1;
  }
  return a === b ? 0 : a < b ? -1 : 1;
}

/// SemVer precedence: negative when `a` is lower, zero when equal.
export function compareVersions(a: Version, b: Version): number {
  for (const field of ['major', 'minor', 'patch'] as const) {
    if (a[field] !== b[field]) {
      return a[field] < b[field] ? -1 : 1;
    }
  }
  if (a.prerelease.length === 0 || b.prerelease.length === 0) {
    return b.prerelease.length - a.prerelease.length;
  }
  for (let i = 0; i < Math.min(a.prerelease.length, b.prerelease.length); i++) {
    const order = compareIdentifiers(a.prerelease[i], b.prerelease[i]);
    if (order !== 0) {
      return order;
    }
  }
  return a.prerelease.length - b.prerelease.length;
}

/// The smallest ordinary bump past `base`: its release for a prerelease,
/// else the next patch.
export function nextVersion(base: Version): Version {
  return base.prerelease.length > 0
    ? { ...base, prerelease: [] }
    : { ...base, patch: base.patch + 1n, prerelease: [] };
}

export function nextMajor(base: Version): Version {
  return { major: base.major + 1n, minor: 0n, patch: 0n, prerelease: [] };
}

/// JSON with object keys sorted, so equal values compare equal as text.
function canonical(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map(canonical).join(',')}]`;
  }
  if (value !== null && typeof value === 'object') {
    const entries = Object.entries(value).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
    return `{${entries.map(([key, item]) => `${JSON.stringify(key)}:${canonical(item)}`).join(',')}}`;
  }
  return JSON.stringify(value) ?? 'undefined';
}

/// The template dependency fields whose values differ.
export function changedTemplateKeys(
  base: Record<string, unknown>,
  head: Record<string, unknown>,
): string[] {
  return TEMPLATE_DEPENDENCY_KEYS.filter((key) => canonical(base[key]) !== canonical(head[key]));
}

export type Input = {
  base: string;
  head: unknown;
  runtimeChanged: boolean;
  templateKeys: string[];
  changedFiles: string[];
};

export type Verdict = { ok: boolean; message: string };

/// Whether HEAD's version is right for its runtime change, and why.
export function verdict(input: Input): Verdict {
  const base = parseVersion(input.base);
  if (!base) {
    throw new Error(`the base's ${TEAMMATE_PACKAGE} "version" ${input.base} is not SemVer`);
  }
  if (!input.runtimeChanged) {
    return {
      ok: true,
      message: "The teammate runtime's derivation is the base's, so its version needn't change.",
    };
  }
  const files =
    input.changedFiles.length === 0
      ? ''
      : `: ${input.changedFiles.slice(0, 5).join(', ')}${input.changedFiles.length > 5 ? ', …' : ''}`;
  const templateChanged = input.templateKeys.length > 0;
  const reason = templateChanged
    ? `the template's dependencies changed (${TEMPLATE_PACKAGE}: ${input.templateKeys.join(', ')})`
    : `the teammate runtime changed (.#macro-agent-runtime's derivation differs from the base's${files})`;
  const minimum = formatVersion(templateChanged ? nextMajor(base) : nextVersion(base));
  const ask =
    `${TEAMMATE_PACKAGE}: ${reason}, so bump "version" from ${input.base} to at least ${minimum}` +
    (templateChanged ? '' : ` (or ${formatVersion(nextMajor(base))} if the template's dependencies changed)`);

  const head = parseVersion(input.head);
  if (!head) {
    return {
      ok: false,
      message: `${ask}. It is ${JSON.stringify(input.head)}, which is not a SemVer version (major.minor.patch, optionally -prerelease, without +build).`,
    };
  }
  const raised = compareVersions(head, base) > 0;
  if (!raised || (templateChanged && head.major <= base.major)) {
    const now = formatVersion(head) === input.base ? '' : ` (it is ${formatVersion(head)})`;
    return { ok: false, message: `${ask}${now}.` };
  }
  return {
    ok: true,
    message: `The teammate runtime changed and "version" goes from ${input.base} to ${formatVersion(head)}.`,
  };
}

function env(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`${name} is not set`);
  }
  return value;
}

function git(...args: string[]): string {
  return execFileSync('git', args, { encoding: 'utf8', maxBuffer: MAX_OUTPUT });
}

function packageAt(sha: string, path: string): Record<string, unknown> {
  return JSON.parse(git('show', `${sha}:${path}`));
}

/// The runtime's derivation at `sha`, evaluated from the commit itself.
function derivation(root: string, sha: string): string {
  return execFileSync(
    'nix',
    ['eval', '--raw', `git+file://${root}?rev=${sha}&shallow=1#macro-agent-runtime.drvPath`],
    { encoding: 'utf8', maxBuffer: MAX_OUTPUT, stdio: ['ignore', 'pipe', 'inherit'] },
  ).trim();
}

export async function main() {
  const root = git('rev-parse', '--show-toplevel').trim();
  const baseSha = git('rev-parse', '--verify', `${env('BASE_REV')}^{commit}`).trim();
  const headSha = git('rev-parse', '--verify', 'HEAD^{commit}').trim();
  const [baseDrv, headDrv] = [derivation(root, baseSha), derivation(root, headSha)];
  console.log(`base ${baseSha}: ${baseDrv}\nhead ${headSha}: ${headDrv}`);

  const pathspecs = env('RUNTIME_PATHS')
    .split('\n')
    .filter(Boolean)
    .map((glob) => `:(glob)${glob}`);
  const result = verdict({
    base: String(packageAt(baseSha, TEAMMATE_PACKAGE).version),
    head: packageAt(headSha, TEAMMATE_PACKAGE).version,
    runtimeChanged: baseDrv !== headDrv,
    templateKeys: changedTemplateKeys(
      packageAt(baseSha, TEMPLATE_PACKAGE),
      packageAt(headSha, TEMPLATE_PACKAGE),
    ),
    changedFiles: git('diff', '--name-only', baseSha, headSha, '--', ...pathspecs)
      .split('\n')
      .filter(Boolean),
  });
  if (result.ok) {
    console.log(result.message);
  } else {
    console.log(`::error file=${TEAMMATE_PACKAGE}::${result.message}`);
    process.exitCode = 1;
  }
}
