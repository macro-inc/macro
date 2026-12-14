// Shared lane manifest, commit-status helpers, two-tree path matching, and
// atomic compare-and-swap ref updates for the post-merge CI train.

import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export const REPOSITORY = 'macro-inc/macro-internal';
export const MAIN_BRANCH = 'main';
export const LAST_GREEN_BRANCH = 'last-green';
export const CHECKPOINT_BRANCH = 'train/checkpoint';
export const ZERO_OID = '0'.repeat(40);

export type LaneName = 'static' | 'web' | 'rust' | 'e2e';

export type FeedbackPolicy = {
  /** Minimum new commits since the lane's last sample before looking ahead. */
  commits: number;
  /** Minimum elapsed minutes since the lane's last sample before looking ahead. */
  minutes: number;
};

export type LaneConfig = {
  name: LaneName;
  workflow: string;
  displayName: string;
  context: `train/${LaneName}`;
  gating: boolean;
  /** Non-null lanes can run fast feedback on main while slower checkpoint lanes finish. */
  feedback: FeedbackPolicy | null;
  /**
   * Complete input globs for this lane. When a two-tree `git diff-tree` between
   * a verified ancestor and a new checkpoint matches none of these globs, the
   * lane's inputs are bit-for-bit identical and the pass carries forward without
   * spinning up a runner.
   */
  paths: readonly string[];
};

const SHARED_TOOLCHAIN_PATHS: readonly string[] = [
  '.github/actions/**',
  'flake.nix',
  'flake.lock',
  'nix/**',
  'nix-support/**',
  'tooling/xtask/crates/xtask_workflows/**',
];

const WEB_INPUT_PATHS: readonly string[] = [
  ...SHARED_TOOLCHAIN_PATHS,
  'apps/web/**',
  'packages/**',
  'package.json',
  'bun.lock',
  'rust-toolchain.toml',
  'Cargo.toml',
  'Cargo.lock',
  'crates/ai/agent_fold/**',
  'crates/platform/natural_time/**',
  'crates/engines/**',
  'crates/local_cache/**',
  'services/sync_service/**',
  'crates/types/models/macro_sync_service_jwt/**',
  'crates/platform/telemetry/worker_rs_otel/**',
  '.github/workflows/web-app-tests.yml',
];

const RUST_INPUT_PATHS: readonly string[] = [
  ...SHARED_TOOLCHAIN_PATHS,
  'Cargo.toml',
  'Cargo.lock',
  'Cross.toml',
  'clippy.toml',
  'deny.toml',
  'rust-toolchain.toml',
  '.cargo/**',
  '.config/**',
  '.sqlx/**',
  'crates/**',
  'services/**',
  'vendor/**',
  'tooling/xtask/**',
  'static_assets/**',
  'infra/stacks/internal-pki/**',
  'packages/sdk/**',
  'packages/sdk-docs/**',
  'packages/code-mode-sdk/**',
  'bun.lock',
  '.github/services-config.json',
  '.github/workflows/cloud_storage_tests.yml',
];

export const LANES: readonly LaneConfig[] = [
  {
    name: 'static',
    workflow: 'train_static.yml',
    displayName: 'Main Train · Static',
    context: 'train/static',
    gating: true,
    feedback: { commits: 1, minutes: 2 },
    paths: [
      ...SHARED_TOOLCHAIN_PATHS,
      'apps/**',
      'packages/**',
      'crates/**',
      'services/**',
      'tooling/**',
      'infra/**',
      'checks/**',
      'rules/**',
      'static_assets/**',
      'vendor/**',
      'Cargo.toml',
      'Cargo.lock',
      'Cross.toml',
      'clippy.toml',
      'deny.toml',
      'rust-toolchain.toml',
      'package.json',
      'bun.lock',
      'buf.yaml',
      'sgconfig.yml',
      'feature-flags.json',
      '.cargo/**',
      '.config/**',
      '.sqlx/**',
      '.github/services-config.json',
      '.github/kafka-cluster-topics.json',
      '.github/actionlint.yaml',
      '.github/zizmor.yml',
      '.github/workflows/**',
    ],
  },
  {
    name: 'web',
    workflow: 'train_web.yml',
    displayName: 'Main Train · Web',
    context: 'train/web',
    gating: true,
    feedback: { commits: 5, minutes: 5 },
    paths: [...WEB_INPUT_PATHS, '.github/workflows/train_web.yml'],
  },
  {
    name: 'rust',
    workflow: 'train_rust.yml',
    displayName: 'Main Train · Rust',
    context: 'train/rust',
    gating: true,
    feedback: null,
    paths: [...RUST_INPUT_PATHS, '.github/workflows/train_rust.yml'],
  },
  {
    name: 'e2e',
    workflow: 'train_e2e.yml',
    displayName: 'Main Train · E2E',
    context: 'train/e2e',
    gating: true,
    feedback: null,
    paths: [...WEB_INPUT_PATHS, '.github/workflows/train_e2e.yml'],
  },
];

export function laneByName(name: string): LaneConfig {
  const found = LANES.find((lane) => lane.name === name);
  if (!found) {
    throw new Error(`Unknown train lane: ${name}`);
  }
  return found;
}

export function isFullSha(value: string | undefined | null): value is string {
  return typeof value === 'string' && /^[0-9a-f]{40}$/.test(value) && value !== ZERO_OID;
}

export function requireSha(value: string | undefined | null, label: string): string {
  if (!isFullSha(value)) {
    throw new Error(`Expected 40-char commit SHA for ${label}, got: ${String(value)}`);
  }
  return value;
}

export function envRequired(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`Missing required environment variable: ${name}`);
  }
  return value;
}

export type CommitStatusEntry = {
  context: string;
  state: 'pending' | 'success' | 'failure' | 'error';
  description: string | null;
  target_url: string | null;
  updated_at?: string;
};

export type WorkflowRunEntry = {
  id: number;
  run_number: number;
  run_attempt: number;
  head_sha: string;
  head_branch: string;
  event: string;
  status: string;
  conclusion: string | null;
  created_at: string;
  updated_at: string;
  html_url: string;
  path: string;
};

/**
 * Pure glob matcher mirroring Git pathspec semantics (`**`, `*`, `?`), used for
 * suspect-commit scoring and unit tests without shelling out to git.
 */
export function globMatchesPath(glob: string, filePath: string): boolean {
  let regex = '^';
  for (let i = 0; i < glob.length; i++) {
    const ch = glob[i];
    if (ch === '*' && glob[i + 1] === '*') {
      if (glob[i + 2] === '/') {
        regex += '(?:.*/)?';
        i += 2;
      } else {
        regex += '.*';
        i += 1;
      }
    } else if (ch === '*') {
      regex += '[^/]*';
    } else if (ch === '?') {
      regex += '[^/]';
    } else {
      regex += ch.replace(/[.+^${}()|[\]\\]/g, '\\$&');
    }
  }
  regex += '$';
  return new RegExp(regex).test(filePath);
}

export function pathsMatchGlobs(changedFiles: readonly string[], globs: readonly string[]): boolean {
  return changedFiles.some((file) => globs.some((glob) => globMatchesPath(glob, file)));
}

/**
 * GitHub REST request with bounded retries on transient 5xx and rate limits.
 */
export async function githubRest<T = unknown>(
  token: string,
  method: 'GET' | 'POST' | 'PATCH' | 'PUT' | 'DELETE',
  path: string,
  body?: unknown,
  options?: { allow404?: boolean },
): Promise<T | null> {
  const apiBase = process.env.GITHUB_API_URL ?? 'https://api.github.com';
  for (let attempt = 1; ; attempt++) {
    const { response, text } = await fetch(`${apiBase}${path}`, {
      method,
      headers: {
        accept: 'application/vnd.github+json',
        authorization: `Bearer ${token}`,
        'x-github-api-version': '2022-11-28',
        ...(body === undefined ? {} : { 'content-type': 'application/json' }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    })
      .then(async (res) => ({ response: res, text: await res.text() }))
      .catch((err: unknown) => ({ response: null, text: String(err) }));

    if (options?.allow404 && response?.status === 404) {
      return null;
    }

    if (response?.ok) {
      if (response.status === 204 || text.trim() === '') {
        return null;
      }
      return JSON.parse(text) as T;
    }

    const rateLimited = response?.status === 429 || (response?.status === 403 && /rate limit/i.test(text));
    const retryable = response === null || response.status >= 500 || rateLimited;
    if (attempt >= 3 || !retryable) {
      throw new Error(`${method} ${path}: ${response ? `HTTP ${response.status}` : 'network error'} ${text}`);
    }
    const retryAfter = Number(response?.headers.get('retry-after'));
    const waitSec = retryAfter > 0 && retryAfter <= 60 ? retryAfter : 3 * attempt;
    await new Promise((resolve) => setTimeout(resolve, waitSec * 1000));
  }
}

/**
 * GitHub GraphQL request for atomic ref compare-and-swap mutations.
 */
export async function githubGraphql<T = unknown>(
  token: string,
  query: string,
  variables: Record<string, unknown>,
): Promise<T> {
  const endpoint = process.env.GITHUB_GRAPHQL_URL ?? 'https://api.github.com/graphql';
  const response = await fetch(endpoint, {
    method: 'POST',
    headers: {
      accept: 'application/vnd.github+json',
      authorization: `Bearer ${token}`,
      'content-type': 'application/json',
    },
    body: JSON.stringify({ query, variables }),
  });
  const text = await response.text();
  if (!response.ok) {
    throw new Error(`GraphQL HTTP ${response.status}: ${text}`);
  }
  const parsed = JSON.parse(text) as { data?: T; errors?: { message?: string }[] };
  if (parsed.errors?.length) {
    throw new Error(`GraphQL error: ${parsed.errors.map((e) => e.message ?? JSON.stringify(e)).join('; ')}`);
  }
  if (!parsed.data) {
    throw new Error('GraphQL response missing data');
  }
  return parsed.data;
}

/**
 * Atomic compare-and-swap update of `refs/heads/<branch>`. Uses `beforeOid`
 * (`ZERO_OID` on creation) so concurrent writers can never rewind or clobber a
 * newer commit.
 */
export async function updateRefCas(
  token: string,
  repositoryId: string,
  branch: string,
  beforeOid: string | null,
  afterOid: string,
  force: boolean,
): Promise<void> {
  requireSha(afterOid, `${branch} afterOid`);
  const before = beforeOid ? requireSha(beforeOid, `${branch} beforeOid`) : ZERO_OID;
  const query = `mutation AdvanceRef($input: UpdateRefsInput!) {
    updateRefs(input: $input) { clientMutationId }
  }`;
  await githubGraphql(token, query, {
    input: {
      repositoryId,
      clientMutationId: `train-${branch}-${afterOid.slice(0, 12)}`,
      refUpdates: [
        {
          name: `refs/heads/${branch}`,
          beforeOid: before,
          afterOid,
          force,
        },
      ],
    },
  });
}

/**
 * Exact two-tree comparison via bare blobless `git fetch` + `git diff-tree`.
 * Unlike GitHub's Compare API (which truncates file lists at 300 entries),
 * `diff-tree` evaluates every file in arbitrarily large batches without
 * downloading blobs or checking out code.
 */
export function remoteTreesHaveMatchingChanges(
  repo: string,
  token: string,
  baseSha: string,
  headSha: string,
  globs: readonly string[],
): boolean {
  requireSha(baseSha, 'diff base');
  requireSha(headSha, 'diff head');
  if (baseSha === headSha) {
    return false;
  }
  const dir = mkdtempSync(join(tmpdir(), 'train-diff-'));
  const auth = Buffer.from(`x-access-token:${token}`).toString('base64');
  const gitEnv = {
    PATH: process.env.PATH,
    HOME: dir,
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_TERMINAL_PROMPT: '0',
    GIT_ALLOW_PROTOCOL: 'https',
  };
  const runGit = (args: string[], allowExit1 = false) => {
    const res = spawnSync('git', ['--no-replace-objects', ...args], {
      cwd: dir,
      env: gitEnv,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
      timeout: 60_000,
    });
    if (res.status === 0 || (allowExit1 && res.status === 1)) {
      return res.status;
    }
    throw new Error(`git ${args[0]} failed (exit ${res.status}): ${res.stderr}`);
  };
  try {
    runGit(['init', '--bare', '--template=']);
    runGit([
      '-c',
      'http.followRedirects=false',
      '-c',
      `http.https://github.com/.extraheader=AUTHORIZATION: basic ${auth}`,
      'fetch',
      '--no-tags',
      '--no-recurse-submodules',
      '--depth=1',
      '--filter=blob:none',
      `https://github.com/${repo}.git`,
      baseSha,
      headSha,
    ]);
    const pathspecs = globs.map((g) => `:(top,glob)${g}`);
    const status = runGit(
      ['diff-tree', '-r', '--quiet', '--no-renames', '--no-ext-diff', '--no-textconv', baseSha, headSha, '--', ...pathspecs],
      true,
    );
    return status === 1;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
