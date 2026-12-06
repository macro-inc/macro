// The PR check `PR CI` runs when packages/teammate's or the starter
// template's package.json changes. People own the version's major.minor and
// the release workflow owns its patch, so a PR keeps the base's version or
// moves to a greater major or minor at patch 0. It guards the template
// contract: when
// the template's dependency fields (the ones the guest updater compares,
// `compatible_package` in tooling/teammates_admin/src/guest/transaction) or
// packages/teammate's `muppetApi` change against the base (`BASE_REV`), the
// teammate's major must go up, since agents on the old contract can't take
// the new runtime. Ordinary runtime changes need no bump: the Teammate
// runtime release workflow numbers their patches on main. The version must
// stay plain major.minor.patch, which is all that workflow releases.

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

/// A plain major.minor.patch version.
export type Version = { major: bigint; minor: bigint; patch: bigint };

export function formatVersion(version: Version): string {
  return `${version.major}.${version.minor}.${version.patch}`;
}

/// Negative when `a` is lower, zero when equal.
export function compareVersions(a: Version, b: Version): number {
  for (const field of ['major', 'minor', 'patch'] as const) {
    if (a[field] !== b[field]) {
      return a[field] < b[field] ? -1 : 1;
    }
  }
  return 0;
}

const PLAIN = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

export function parseVersion(text: unknown): Version | undefined {
  if (typeof text !== 'string') {
    return undefined;
  }
  const match = PLAIN.exec(text);
  if (!match) {
    return undefined;
  }
  return { major: BigInt(match[1]), minor: BigInt(match[2]), patch: BigInt(match[3]) };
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

/// The base's and head's packages/teammate and template package.json.
export type Input = {
  baseTeammate: Record<string, unknown>;
  headTeammate: Record<string, unknown>;
  baseTemplate: Record<string, unknown>;
  headTemplate: Record<string, unknown>;
};

export type Verdict = { ok: boolean; message: string };

/// Whether HEAD's version is right for its contract change, and why.
export function verdict(input: Input): Verdict {
  const baseText = String(input.baseTeammate.version);
  const base = parseVersion(baseText);
  if (!base) {
    throw new Error(`the base's ${TEAMMATE_PACKAGE} "version" ${baseText} is not major.minor.patch`);
  }
  const head = parseVersion(input.headTeammate.version);
  if (!head) {
    return {
      ok: false,
      message:
        `${TEAMMATE_PACKAGE}: "version" ${JSON.stringify(input.headTeammate.version)} must be ` +
        'major.minor.patch, without a prerelease or build metadata: the Teammate runtime release ' +
        `publishes only those. Set it back to ${baseText}, or to a new major or minor.`,
    };
  }

  const reasons: string[] = [];
  const templateKeys = changedTemplateKeys(input.baseTemplate, input.headTemplate);
  if (templateKeys.length > 0) {
    reasons.push(`the template's dependencies changed (${TEMPLATE_PACKAGE}: ${templateKeys.join(', ')})`);
  }
  const [baseApi, headApi] = [input.baseTeammate.muppetApi, input.headTeammate.muppetApi];
  if (canonical(baseApi) !== canonical(headApi)) {
    reasons.push(`"muppetApi" changed from ${canonical(baseApi)} to ${canonical(headApi)}`);
  }
  const headText = formatVersion(head);
  const nextMajor = `${base.major + 1n}.0.0`;
  if (reasons.length > 0 && head.major <= base.major) {
    return {
      ok: false,
      message: `${TEAMMATE_PACKAGE}: bump "version" from ${baseText} to ${nextMajor}: ${reasons.join(', and ')}.`,
    };
  }
  if (compareVersions(head, base) < 0) {
    return {
      ok: false,
      message: `${TEAMMATE_PACKAGE}: "version" ${headText} is lower than the base's ${baseText}; set it back to ${baseText}, or raise the major or minor.`,
    };
  }
  if (head.major === base.major && head.minor === base.minor) {
    if (head.patch !== base.patch) {
      return {
        ok: false,
        message: `${TEAMMATE_PACKAGE}: set "version" back to ${baseText}: the Teammate runtime release numbers patches on main, so a pull request changes only the major or minor.`,
      };
    }
    return {
      ok: true,
      message: "The template contract and version are unchanged; the release workflow numbers this runtime's patch.",
    };
  }
  if (head.patch !== 0n) {
    return {
      ok: false,
      message: `${TEAMMATE_PACKAGE}: set "version" to ${head.major}.${head.minor}.0: a new major or minor starts at patch 0, and the Teammate runtime release numbers patches on main.`,
    };
  }
  return { ok: true, message: `"version" goes from ${baseText} to ${headText}.` };
}

function env(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`${name} is not set`);
  }
  return value;
}

function packageAt(rev: string, path: string): Record<string, unknown> {
  return JSON.parse(execFileSync('git', ['show', `${rev}:${path}`], { encoding: 'utf8', maxBuffer: MAX_OUTPUT }));
}

export async function main() {
  const base = env('BASE_REV');
  const result = verdict({
    baseTeammate: packageAt(base, TEAMMATE_PACKAGE),
    headTeammate: packageAt('HEAD', TEAMMATE_PACKAGE),
    baseTemplate: packageAt(base, TEMPLATE_PACKAGE),
    headTemplate: packageAt('HEAD', TEMPLATE_PACKAGE),
  });
  if (result.ok) {
    console.log(result.message);
  } else {
    console.log(`::error file=${TEAMMATE_PACKAGE}::${result.message}`);
    process.exitCode = 1;
  }
}
