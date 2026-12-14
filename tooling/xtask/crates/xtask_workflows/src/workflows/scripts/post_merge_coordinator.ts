// Stateless, level-triggered coordinator for the post-merge CI train.
//
// Invariants:
// 1. `refs/heads/train/checkpoint` stays pinned at one commit SHA `P` until
//    every gating lane has a terminal verdict (`success` or `failure`) on `P`.
// 2. Lane verdicts are stored immutably as commit statuses (`train/<lane>`) on
//    the tested SHA. Fast-feedback passes on `main` are reused automatically
//    when `train/checkpoint` advances to that SHA.
// 3. When a two-tree `git diff-tree` between a verified ancestor and `P` has
//    zero files matching a lane's input globs, the pass carries forward to `P`
//    with zero runner spend.
// 4. When all gating lanes are green on `P` and `hold` is false, `last-green`
//    advances monotonically via atomic GraphQL CAS (`beforeOid`, `force: false`).
//    No `.github/workflows` whole-tree pin exists, so routine workflow edits
//    never freeze `last-green`.

import { appendFileSync } from 'node:fs';
import {
  CHECKPOINT_BRANCH,
  type CommitStatusEntry,
  LANES,
  LAST_GREEN_BRANCH,
  type LaneConfig,
  type LaneName,
  MAIN_BRANCH,
  type WorkflowRunEntry,
  envRequired,
  githubRest,
  isFullSha,
  remoteTreesHaveMatchingChanges,
  updateRefCas,
} from './post_merge_lanes.ts';

export type AncestryResult = {
  status: 'ahead' | 'identical' | 'behind' | 'diverged';
  aheadBy: number;
};

export type CoordinatorApi = {
  getRepoNodeId(): Promise<string>;
  getBranchSha(branch: string): Promise<string | null>;
  getFirstParentHistory(tipSha: string, count: number): Promise<string[]>;
  compareAncestry(baseSha: string, headSha: string): Promise<AncestryResult>;
  getCommitStatuses(sha: string): Promise<CommitStatusEntry[]>;
  postCommitStatus(sha: string, context: string, state: 'pending' | 'success' | 'failure', description: string, targetUrl?: string): Promise<void>;
  listLaneRuns(workflow: string, opts?: { headSha?: string; branch?: string; perPage?: number }): Promise<WorkflowRunEntry[]>;
  hasMatchingChanges(baseSha: string, headSha: string, globs: readonly string[]): Promise<boolean>;
  dispatchLane(workflow: string, ref: string, inputs: { sha: string; base: string; mode: 'checkpoint' | 'feedback' }): Promise<void>;
  advanceCheckpointRef(beforeSha: string | null, afterSha: string): Promise<void>;
  advanceLastGreenRef(beforeSha: string | null, afterSha: string): Promise<void>;
};

export type CoordinatorConfig = {
  nowMs: number;
  holdLastGreen: boolean;
  /** Force every lane to run without carry-forward (nightly defense-in-depth sweep). */
  forceFull: boolean;
  /** How many first-parent commits to inspect when locating the newest ancestor pass per lane. */
  historyWindow: number;
};

export type LaneAction =
  | { lane: LaneName; action: 'already-passed' }
  | { lane: LaneName; action: 'already-failed' }
  | { lane: LaneName; action: 'in-progress'; runId: number }
  | { lane: LaneName; action: 'healed-failure'; runId: number }
  | { lane: LaneName; action: 'carried-forward'; fromSha: string }
  | { lane: LaneName; action: 'dispatched-checkpoint'; baseSha: string }
  | { lane: LaneName; action: 'dispatched-feedback'; sha: string; reason: 'volume' | 'age' };

export type ReconcileResult = {
  mainSha: string;
  checkpointSha: string;
  lastGreenBefore: string | null;
  lastGreenAfter: string | null;
  checkpointState: 'running' | 'passed' | 'failed';
  promoted: boolean;
  rolledToMain: boolean;
  actions: LaneAction[];
};

const TERMINAL_FAILED_CONCLUSIONS = new Set(['failure', 'timed_out', 'cancelled', 'startup_failure', 'action_required']);
const ACTIVE_STATUSES = new Set(['queued', 'in_progress', 'waiting', 'pending', 'requested']);

function latestStatusByContext(statuses: readonly CommitStatusEntry[]): Map<string, CommitStatusEntry> {
  // GitHub returns commit statuses newest-first.
  const map = new Map<string, CommitStatusEntry>();
  for (const entry of statuses) {
    if (!map.has(entry.context)) {
      map.set(entry.context, entry);
    }
  }
  return map;
}

/**
 * Find the newest strict ancestor of `targetSha` in `history` (newest-first)
 * whose `lane.context` status is `success`.
 */
async function findNewestAncestorPass(
  api: CoordinatorApi,
  lane: LaneConfig,
  targetSha: string,
  history: readonly string[],
  fallbackAncestorSha: string | null,
  statusCache: Map<string, Map<string, CommitStatusEntry>>,
): Promise<string | null> {
  const targetIndex = history.indexOf(targetSha);
  const candidates = targetIndex >= 0 ? [...history.slice(targetIndex + 1)] : [];
  if (fallbackAncestorSha && fallbackAncestorSha !== targetSha && !candidates.includes(fallbackAncestorSha)) {
    const rel = await api.compareAncestry(fallbackAncestorSha, targetSha);
    if (rel.status === 'ahead') {
      candidates.push(fallbackAncestorSha);
    }
  }
  for (const sha of candidates) {
    let byContext = statusCache.get(sha);
    if (!byContext) {
      byContext = latestStatusByContext(await api.getCommitStatuses(sha));
      statusCache.set(sha, byContext);
    }
    if (byContext.get(lane.context)?.state === 'success') {
      return sha;
    }
  }
  return null;
}

/**
 * Reconcile a single pinned checkpoint SHA: heal crashed runs, carry forward
 * unaffected lanes, or dispatch missing lanes.
 */
async function reconcilePinnedCheckpoint(
  api: CoordinatorApi,
  checkpointSha: string,
  history: readonly string[],
  lastGreenSha: string | null,
  statusCache: Map<string, Map<string, CommitStatusEntry>>,
  forceFull: boolean,
): Promise<{
  state: 'running' | 'passed' | 'failed';
  laneStates: Map<LaneName, 'passed' | 'failed' | 'running'>;
  actions: LaneAction[];
}> {
  const statuses = latestStatusByContext(await api.getCommitStatuses(checkpointSha));
  statusCache.set(checkpointSha, statuses);

  const actions: LaneAction[] = [];
  const laneStates = new Map<LaneName, 'passed' | 'failed' | 'running'>();

  for (const lane of LANES) {
    const existing = statuses.get(lane.context);
    if (existing?.state === 'success' && !forceFull) {
      laneStates.set(lane.name, 'passed');
      actions.push({ lane: lane.name, action: 'already-passed' });
      continue;
    }
    if (existing?.state === 'failure' || existing?.state === 'error') {
      if (!forceFull) {
        laneStates.set(lane.name, 'failed');
        actions.push({ lane: lane.name, action: 'already-failed' });
        continue;
      }
    }

    const runs = await api.listLaneRuns(lane.workflow, { headSha: checkpointSha, perPage: 10 });
    const active = runs.find((run) => ACTIVE_STATUSES.has(run.status));
    if (active) {
      laneStates.set(lane.name, 'running');
      actions.push({ lane: lane.name, action: 'in-progress', runId: active.id });
      continue;
    }

    // If a checkpoint run already finished badly without posting a status (e.g.
    // runner killed or startup failure), self-heal by recording failure so the
    // checkpoint cannot wedge indefinitely.
    const latestRun = runs[0];
    if (!forceFull && latestRun && latestRun.status === 'completed' && TERMINAL_FAILED_CONCLUSIONS.has(latestRun.conclusion ?? '')) {
      await api.postCommitStatus(
        checkpointSha,
        lane.context,
        'failure',
        `Lane run #${latestRun.run_number} ended ${latestRun.conclusion}`,
        latestRun.html_url,
      );
      laneStates.set(lane.name, 'failed');
      actions.push({ lane: lane.name, action: 'healed-failure', runId: latestRun.id });
      continue;
    }

    const ancestorPass = await findNewestAncestorPass(api, lane, checkpointSha, history, lastGreenSha, statusCache);
    if (!forceFull && ancestorPass) {
      const changed = await api.hasMatchingChanges(ancestorPass, checkpointSha, lane.paths);
      if (!changed) {
        await api.postCommitStatus(
          checkpointSha,
          lane.context,
          'success',
          `Carry-forward from ${ancestorPass.slice(0, 7)}: no ${lane.name} inputs changed`,
        );
        laneStates.set(lane.name, 'passed');
        actions.push({ lane: lane.name, action: 'carried-forward', fromSha: ancestorPass });
        continue;
      }
    }

    const baseSha = forceFull ? '' : (ancestorPass ?? '');
    await api.dispatchLane(lane.workflow, CHECKPOINT_BRANCH, {
      sha: checkpointSha,
      base: baseSha,
      mode: 'checkpoint',
    });
    laneStates.set(lane.name, 'running');
    actions.push({ lane: lane.name, action: 'dispatched-checkpoint', baseSha });
  }

  const gatingStates = LANES.filter((lane) => lane.gating).map((lane) => laneStates.get(lane.name));
  const state: 'running' | 'passed' | 'failed' = gatingStates.some((s) => s === 'running')
    ? 'running'
    : gatingStates.every((s) => s === 'passed')
      ? 'passed'
      : 'failed';

  return { state, laneStates, actions };
}

/**
 * While slower checkpoint lanes are still running on `checkpointSha`, allow
 * fast lanes that already finished their checkpoint work to look ahead on
 * `main`. Their passes post commit statuses on `mainSha` and are automatically
 * reused when the next checkpoint pins `mainSha`.
 */
async function maybeDispatchFastFeedback(
  api: CoordinatorApi,
  mainSha: string,
  checkpointSha: string,
  lastGreenSha: string | null,
  laneStates: Map<LaneName, 'passed' | 'failed' | 'running'>,
  history: readonly string[],
  statusCache: Map<string, Map<string, CommitStatusEntry>>,
  nowMs: number,
): Promise<LaneAction[]> {
  if (mainSha === checkpointSha) {
    return [];
  }
  const mainStatuses = latestStatusByContext(await api.getCommitStatuses(mainSha));
  statusCache.set(mainSha, mainStatuses);
  const actions: LaneAction[] = [];

  for (const lane of LANES) {
    if (!lane.feedback) {
      continue;
    }
    if (laneStates.get(lane.name) === 'running') {
      continue;
    }
    if (mainStatuses.has(lane.context)) {
      continue;
    }

    const runs = await api.listLaneRuns(lane.workflow, { branch: MAIN_BRANCH, perPage: 10 });
    if (runs.some((run) => ACTIVE_STATUSES.has(run.status))) {
      continue;
    }
    const lastSample = runs.find(
      (run) => run.status === 'completed' && run.conclusion !== 'skipped' && run.conclusion !== 'cancelled',
    );
    const sampleSha = lastSample?.head_sha ?? checkpointSha;
    if (sampleSha === mainSha) {
      continue;
    }

    const ancestry = await api.compareAncestry(sampleSha, mainSha);
    if (ancestry.status !== 'ahead') {
      continue;
    }
    const ageMs = lastSample ? Math.max(0, nowMs - Date.parse(lastSample.created_at)) : Number.POSITIVE_INFINITY;
    const byVolume = ancestry.aheadBy >= lane.feedback.commits;
    const byAge = ageMs >= lane.feedback.minutes * 60_000;
    if (!byVolume && !byAge) {
      continue;
    }

    const changed = await api.hasMatchingChanges(sampleSha, mainSha, lane.paths);
    if (!changed) {
      continue;
    }

    const ancestorPass = await findNewestAncestorPass(api, lane, mainSha, history, lastGreenSha, statusCache);
    await api.dispatchLane(lane.workflow, MAIN_BRANCH, {
      sha: mainSha,
      base: ancestorPass ?? '',
      mode: 'feedback',
    });
    actions.push({
      lane: lane.name,
      action: 'dispatched-feedback',
      sha: mainSha,
      reason: byVolume ? 'volume' : 'age',
    });
  }

  return actions;
}

/**
 * Full level-triggered reconciliation pass. Safe to call on every push, lane
 * completion, and 5-minute recovery timer.
 */
export async function reconcile(api: CoordinatorApi, config: CoordinatorConfig): Promise<ReconcileResult> {
  const mainSha = await api.getBranchSha(MAIN_BRANCH);
  if (!mainSha) {
    throw new Error(`Missing ${MAIN_BRANCH} branch`);
  }
  const lastGreenBefore = await api.getBranchSha(LAST_GREEN_BRANCH);
  let checkpointSha = await api.getBranchSha(CHECKPOINT_BRANCH);
  const history = await api.getFirstParentHistory(mainSha, config.historyWindow);
  const statusCache = new Map<string, Map<string, CommitStatusEntry>>();

  // Bootstrap or recover if the checkpoint ref is missing or not on main's history.
  if (!checkpointSha) {
    await api.advanceCheckpointRef(null, mainSha);
    checkpointSha = mainSha;
  } else if (checkpointSha !== mainSha) {
    const rel = await api.compareAncestry(checkpointSha, mainSha);
    if (rel.status !== 'ahead') {
      await api.advanceCheckpointRef(checkpointSha, mainSha);
      checkpointSha = mainSha;
    }
  }

  const actions: LaneAction[] = [];
  let lastGreenAfter = lastGreenBefore;
  let promoted = false;
  let rolledToMain = false;

  const tryPromote = async (sha: string) => {
    if (config.holdLastGreen) {
      return;
    }
    let canAdvance = false;
    if (!lastGreenAfter) {
      canAdvance = true;
    } else if (lastGreenAfter !== sha) {
      const rel = await api.compareAncestry(lastGreenAfter, sha);
      canAdvance = rel.status === 'ahead';
    }
    if (canAdvance) {
      await api.advanceLastGreenRef(lastGreenAfter, sha);
      lastGreenAfter = sha;
      promoted = true;
    }
  };

  let pass = await reconcilePinnedCheckpoint(api, checkpointSha, history, lastGreenAfter, statusCache, config.forceFull);
  actions.push(...pass.actions);
  if (pass.state === 'passed') {
    await tryPromote(checkpointSha);
  }

  // Once the pinned checkpoint reaches a terminal verdict (passed OR failed),
  // immediately roll `train/checkpoint` forward to `main` if new commits landed.
  // If every lane on `main` immediately carries forward or reuses fast-feedback
  // passes, promote `last-green` in the same tick without waiting for a timer.
  if (pass.state !== 'running' && checkpointSha !== mainSha) {
    await api.advanceCheckpointRef(checkpointSha, mainSha);
    checkpointSha = mainSha;
    rolledToMain = true;
    pass = await reconcilePinnedCheckpoint(api, mainSha, history, lastGreenAfter, statusCache, false);
    actions.push(...pass.actions);
    if (pass.state === 'passed') {
      await tryPromote(mainSha);
    }
  } else if (pass.state === 'running') {
    const feedback = await maybeDispatchFastFeedback(
      api,
      mainSha,
      checkpointSha,
      lastGreenAfter,
      pass.laneStates,
      history,
      statusCache,
      config.nowMs,
    );
    actions.push(...feedback);
  }

  return {
    mainSha,
    checkpointSha,
    lastGreenBefore,
    lastGreenAfter,
    checkpointState: pass.state,
    promoted,
    rolledToMain,
    actions,
  };
}

/**
 * Live GitHub Actions adapter for `reconcile`.
 * `readToken` (`GITHUB_TOKEN`) handles reads, statuses, and dispatches.
 * `refToken` (`LAST_GREEN_TOKEN`, falling back to `readToken` only for the
 * working `train/checkpoint` ref) advances `last-green` so pushes on
 * `last-green` trigger `Deploy on Push`.
 */
export function liveCoordinatorApi(repo: string, readToken: string, refToken: string): CoordinatorApi {
  let cachedRepoId: string | null = null;
  const getRepoNodeId = async () => {
    if (!cachedRepoId) {
      const info = await githubRest<{ node_id: string }>(readToken, 'GET', `/repos/${repo}`);
      if (!info?.node_id) {
        throw new Error(`Could not resolve node_id for ${repo}`);
      }
      cachedRepoId = info.node_id;
    }
    return cachedRepoId;
  };

  return {
    getRepoNodeId,
    async getBranchSha(branch) {
      const ref = await githubRest<{ object?: { sha?: string } }>(
        readToken,
        'GET',
        `/repos/${repo}/git/ref/heads/${encodeURIComponent(branch)}`,
        undefined,
        { allow404: true },
      );
      return isFullSha(ref?.object?.sha) ? ref.object.sha : null;
    },
    async getFirstParentHistory(tipSha, count) {
      const commits =
        (await githubRest<{ sha: string }[]>(
          readToken,
          'GET',
          `/repos/${repo}/commits?sha=${tipSha}&per_page=${Math.min(100, count)}`,
        )) ?? [];
      return commits.map((c) => c.sha).filter(isFullSha);
    },
    async compareAncestry(baseSha, headSha) {
      if (baseSha === headSha) {
        return { status: 'identical', aheadBy: 0 };
      }
      const data = await githubRest<{ status: AncestryResult['status']; ahead_by: number }>(
        readToken,
        'GET',
        `/repos/${repo}/compare/${baseSha}...${headSha}?per_page=1`,
      );
      if (!data) {
        throw new Error(`Empty compare response for ${baseSha}...${headSha}`);
      }
      return { status: data.status, aheadBy: data.ahead_by ?? 0 };
    },
    async getCommitStatuses(sha) {
      return (await githubRest<CommitStatusEntry[]>(readToken, 'GET', `/repos/${repo}/commits/${sha}/statuses?per_page=100`)) ?? [];
    },
    async postCommitStatus(sha, context, state, description, targetUrl) {
      await githubRest(readToken, 'POST', `/repos/${repo}/statuses/${sha}`, {
        state,
        context,
        description: description.slice(0, 140),
        ...(targetUrl ? { target_url: targetUrl } : {}),
      });
    },
    async listLaneRuns(workflow, opts) {
      const params = new URLSearchParams({ per_page: String(opts?.perPage ?? 10) });
      if (opts?.headSha) {
        params.set('head_sha', opts.headSha);
      }
      if (opts?.branch) {
        params.set('branch', opts.branch);
      }
      const data = await githubRest<{ workflow_runs: WorkflowRunEntry[] }>(
        readToken,
        'GET',
        `/repos/${repo}/actions/workflows/${workflow}/runs?${params}`,
      );
      return data?.workflow_runs ?? [];
    },
    async hasMatchingChanges(baseSha, headSha, globs) {
      return remoteTreesHaveMatchingChanges(repo, readToken, baseSha, headSha, globs);
    },
    async dispatchLane(workflow, ref, inputs) {
      const path = `/repos/${repo}/actions/workflows/${workflow}/dispatches`;
      const body = { ref, inputs };
      // Prefer refToken (LAST_GREEN_TOKEN) when distinct from GH_TOKEN so lane
      // completions trigger workflow_run immediately instead of waiting for the
      // 5m schedule fallback. Fall back to GH_TOKEN if LAST_GREEN_TOKEN lacks
      // actions:write (for example a contents:write-only token).
      if (refToken !== readToken) {
        try {
          await githubRest(refToken, 'POST', path, body);
          return;
        } catch (err) {
          console.warn(`dispatchLane(${workflow}) with LAST_GREEN_TOKEN failed (${String(err)}); falling back to GH_TOKEN`);
        }
      }
      await githubRest(readToken, 'POST', path, body);
    },
    async advanceCheckpointRef(beforeSha, afterSha) {
      const repoId = await getRepoNodeId();
      await updateRefCas(readToken, repoId, CHECKPOINT_BRANCH, beforeSha, afterSha, true);
    },
    async advanceLastGreenRef(beforeSha, afterSha) {
      const repoId = await getRepoNodeId();
      // Always non-force CAS so last-green can only advance monotonically.
      await updateRefCas(refToken, repoId, LAST_GREEN_BRANCH, beforeSha, afterSha, false);
    },
  };
}

export async function main() {
  const repo = envRequired('GITHUB_REPOSITORY');
  const readToken = envRequired('GH_TOKEN');
  // LAST_GREEN_TOKEN (dedicated PAT/GitHub App token) triggers Deploy on Push
  // when last-green advances. Fall back to GH_TOKEN only if unset in shadow tests.
  const refToken = process.env.LAST_GREEN_TOKEN || readToken;
  const holdLastGreen = process.env.POST_MERGE_TRAIN_HOLD === 'true';
  const forceFull = process.env.TRAIN_FORCE_FULL === 'true';

  const result = await reconcile(liveCoordinatorApi(repo, readToken, refToken), {
    nowMs: Date.now(),
    holdLastGreen,
    forceFull,
    historyWindow: 100,
  });

  const lines = [
    '## Post-Merge CI Train',
    '',
    `- \`main\`: \`${result.mainSha.slice(0, 12)}\``,
    `- \`train/checkpoint\`: \`${result.checkpointSha.slice(0, 12)}\` (${result.checkpointState})`,
    `- \`last-green\`: \`${result.lastGreenAfter?.slice(0, 12) ?? 'not established'}\`${result.promoted ? ' (advanced)' : ''}`,
    ...(holdLastGreen ? ['- **Hold active** (`POST_MERGE_TRAIN_HOLD=true`): `last-green` frozen.'] : []),
    '',
    '### Actions',
    ...result.actions.map((a) => `- \`${a.lane}\`: ${JSON.stringify(a)}`),
  ];
  const summary = `${lines.join('\n')}\n`;
  console.log(summary);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary);
  }
}
