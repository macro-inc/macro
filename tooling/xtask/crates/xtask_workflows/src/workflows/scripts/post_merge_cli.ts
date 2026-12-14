// Local CLI for engineers and repair agents to inspect the post-merge CI train,
// pull structured failure triage data, and trigger warm-cache cloud bisection.

import { execFileSync } from 'node:child_process';
import {
  CHECKPOINT_BRANCH,
  type CommitStatusEntry,
  LANES,
  LAST_GREEN_BRANCH,
  type LaneName,
  MAIN_BRANCH,
  REPOSITORY,
  type WorkflowRunEntry,
  githubRest,
  isFullSha,
  laneByName,
} from './post_merge_lanes.ts';
import { type CommitChangeInfo, extractFailedJobs, rankSuspects } from './post_merge_report.ts';

export type LaneStatusSnapshot = {
  lane: LaneName;
  context: string;
  checkpointStatus: 'pending' | 'success' | 'failure' | 'error';
  description: string;
  mainStatus: 'pending' | 'success' | 'failure' | 'error' | null;
  mainDescription: string;
  latestRun: {
    id: number;
    status: string;
    conclusion: string | null;
    sha: string;
    branch?: string;
    url: string;
  } | null;
};

export type TrainStatusPayload = {
  repository: string;
  mode: string;
  hold: boolean;
  main: string;
  lastGreen: string | null;
  checkpoint: string | null;
  commitsBehindMain: number | null;
  checkpointAheadOfLastGreen: number | null;
  mainAheadOfCheckpoint: number | null;
  lanes: LaneStatusSnapshot[];
};

const ACTIVE_RUN_STATUSES = new Set(['queued', 'in_progress', 'waiting', 'pending', 'requested']);

function resolveToken(): string {
  if (process.env.GH_TOKEN) {
    return process.env.GH_TOKEN;
  }
  return execFileSync('gh', ['auth', 'token'], { encoding: 'utf8' }).trim();
}

async function getRefSha(token: string, branch: string): Promise<string | null> {
  const ref = await githubRest<{ object?: { sha?: string } }>(
    token,
    'GET',
    `/repos/${REPOSITORY}/git/ref/heads/${encodeURIComponent(branch)}`,
    undefined,
    { allow404: true },
  );
  return isFullSha(ref?.object?.sha) ? ref.object.sha : null;
}

async function getRepoVariable(token: string, name: string): Promise<string | null> {
  const data = await githubRest<{ value?: string }>(
    token,
    'GET',
    `/repos/${REPOSITORY}/actions/variables/${encodeURIComponent(name)}`,
    undefined,
    { allow404: true },
  );
  return data?.value ?? null;
}

async function commitsBetween(token: string, baseSha: string | null, headSha: string | null): Promise<number | null> {
  if (!baseSha || !headSha) {
    return null;
  }
  if (baseSha === headSha) {
    return 0;
  }
  const compare = await githubRest<{ ahead_by?: number }>(
    token,
    'GET',
    `/repos/${REPOSITORY}/compare/${baseSha}...${headSha}?per_page=1`,
    undefined,
    { allow404: true },
  );
  return compare?.ahead_by ?? null;
}

type Palette = {
  dim: (s: string) => string;
  bold: (s: string) => string;
  green: (s: string) => string;
  cyan: (s: string) => string;
  yellow: (s: string) => string;
  red: (s: string) => string;
};

function makePalette(useColor: boolean): Palette {
  const wrap = (code: string) => (useColor ? (s: string) => `\x1b[${code}m${s}\x1b[0m` : (s: string) => s);
  return {
    dim: wrap('2'),
    bold: wrap('1'),
    green: wrap('32'),
    cyan: wrap('36'),
    yellow: wrap('33'),
    red: wrap('31'),
  };
}

function shortSha(sha: string | null): string {
  return sha ? sha.slice(0, 7) : '-------';
}

function isCarryForward(description: string): boolean {
  return description.startsWith('Carry-forward');
}

function isLaneRunningAt(lane: LaneStatusSnapshot, sha: string | null): boolean {
  return Boolean(sha && lane.latestRun && lane.latestRun.sha === sha && ACTIVE_RUN_STATUSES.has(lane.latestRun.status));
}

function formatCount(n: number | null, suffix: string): string {
  if (n === null) {
    return '';
  }
  return n === 0 ? '0' : `+${n} ${suffix}`;
}

/**
 * Pure ASCII train-track renderer showing where each lane sits along
 * `last-green ──► train/checkpoint ──► main`, including carry-forward skips,
 * active runs, failures, and fast-feedback lookaheads on `main`.
 */
export function renderTrainStatus(payload: TrainStatusPayload, useColor = false): string {
  const c = makePalette(useColor);
  const rule = c.dim('─'.repeat(79));
  const modeTag = payload.hold ? `${payload.mode} · HOLD` : payload.mode;
  const header = `${c.bold('Post-Merge CI Train')}  ${c.dim(`(${payload.repository} · mode: ${modeTag})`)}`;

  const mainShort = shortSha(payload.main);
  const cpSha = payload.checkpoint ?? payload.main;
  const cpShort = shortSha(payload.checkpoint);
  const lgShort = shortSha(payload.lastGreen);

  const caughtUp = Boolean(payload.lastGreen && payload.lastGreen === payload.main && (!payload.checkpoint || payload.checkpoint === payload.main));
  const hasSeparateMain = Boolean(payload.checkpoint && payload.checkpoint !== payload.main);

  const lines: string[] = [header, rule];

  if (caughtUp) {
    lines.push(`  ${c.green('●')} ${c.bold(`last-green = train/checkpoint = main (${mainShort})`)}  ${c.dim('all lanes green · Dev up to date')}`);
    lines.push('');
    for (const lane of payload.lanes) {
      const carry = isCarryForward(lane.description);
      const badge = carry ? c.cyan('CARRY') : c.green('PASS ');
      const rail = carry ? c.cyan('●┄┄●') : c.green('●══●');
      const note = lane.description || (lane.latestRun ? `#${lane.latestRun.id}` : 'verified');
      lines.push(`  ${lane.lane.padEnd(7)} ${rail}  ${badge}  ${c.dim(note)}`);
    }
    lines.push(rule);
    return `${lines.join('\n')}\n`;
  }

  // Exact column alignment for station nodes:
  //   prefix `  ${lane.padEnd(7)} ` = 10 chars
  //   col 10 = startNode (`last-green`)
  //   col 10 + 1 + SPAN_LEFT = midNode (`train/checkpoint` or `main` when uninitialized)
  //   col 10 + 1 + SPAN_LEFT + 1 + SPAN_RIGHT = endNode (`main` when ahead of checkpoint)
  const SPAN_LEFT = 24;
  const SPAN_RIGHT = 20;
  const COL_START = 10;
  const COL_MID = COL_START + 1 + SPAN_LEFT; // 35
  const COL_END = COL_MID + 1 + SPAN_RIGHT; // 56

  const placeAt = (entries: { col: number; text: string; styled?: string }[]): string => {
    let line = '';
    let cursor = 0;
    for (const entry of entries) {
      const target = Math.max(cursor, entry.col - Math.floor(entry.text.length / 2));
      line += ' '.repeat(target - cursor);
      line += entry.styled ?? entry.text;
      cursor = target + entry.text.length;
    }
    return line;
  };

  const lgLabel = payload.lastGreen ? 'last-green' : 'last-green (unset)';
  const midSha = payload.checkpoint ?? payload.main;
  const midShort = shortSha(midSha);
  const midLabel = payload.checkpoint ? 'train/checkpoint' : 'main (init)';
  const lgSub = payload.lastGreen ? '(Dev live)' : '(bootstrapping)';
  const midSub =
    payload.checkpointAheadOfLastGreen !== null
      ? `(${formatCount(payload.checkpointAheadOfLastGreen, 'commits') || 'pinned'})`
      : payload.checkpoint
        ? '(pinned)'
        : '(HEAD)';
  const endSub =
    payload.commitsBehindMain !== null
      ? `(${payload.commitsBehindMain} behind)`
      : `(${formatCount(payload.mainAheadOfCheckpoint, 'ahead') || 'HEAD'})`;

  const labelRow: { col: number; text: string; styled?: string }[] = [
    { col: COL_START, text: lgLabel, styled: c.bold(lgLabel) },
    { col: COL_MID, text: midLabel, styled: c.bold(midLabel) },
  ];
  const shaRow: { col: number; text: string; styled?: string }[] = [
    { col: COL_START, text: lgShort, styled: payload.lastGreen ? c.green(lgShort) : c.dim(lgShort) },
    { col: COL_MID, text: midShort, styled: c.cyan(midShort) },
  ];
  const subRow: { col: number; text: string; styled?: string }[] = [
    { col: COL_START, text: lgSub, styled: c.dim(lgSub) },
    { col: COL_MID, text: midSub, styled: c.dim(midSub) },
  ];
  if (hasSeparateMain) {
    labelRow.push({ col: COL_END, text: 'main', styled: c.bold('main') });
    shaRow.push({ col: COL_END, text: mainShort, styled: c.bold(mainShort) });
    subRow.push({ col: COL_END, text: endSub, styled: c.dim(endSub) });
  }

  lines.push(placeAt(labelRow));
  lines.push(placeAt(shaRow));
  lines.push(placeAt(subRow));
  lines.push('');

  const failingLanes: LaneName[] = [];

  for (const lane of payload.lanes) {
    const startNode = payload.lastGreen ? c.green('●') : c.dim('○');
    const cpRunning = isLaneRunningAt(lane, cpSha);
    const mainRunning =
      hasSeparateMain &&
      Boolean(
        lane.latestRun &&
          lane.latestRun.sha !== cpSha &&
          (!lane.latestRun.branch || lane.latestRun.branch === MAIN_BRANCH) &&
          ACTIVE_RUN_STATUSES.has(lane.latestRun.status),
      );
    const carry = lane.checkpointStatus === 'success' && isCarryForward(lane.description);

    let leftSegment: string;
    let midNode: string;
    if (lane.checkpointStatus === 'success') {
      leftSegment = carry ? c.cyan('┄'.repeat(SPAN_LEFT)) : c.green('═'.repeat(SPAN_LEFT));
      midNode = carry ? c.cyan('●') : c.green('●');
    } else if (lane.checkpointStatus === 'failure' || lane.checkpointStatus === 'error') {
      failingLanes.push(lane.lane);
      const half = Math.floor(SPAN_LEFT / 2);
      leftSegment = c.red(`${'═'.repeat(half)}X${' '.repeat(SPAN_LEFT - half - 1)}`);
      midNode = c.red('○');
    } else if (cpRunning) {
      const half = Math.floor(SPAN_LEFT / 2);
      leftSegment = c.yellow(`${'═'.repeat(half)}>${' '.repeat(SPAN_LEFT - half - 1)}`);
      midNode = c.dim('○');
    } else {
      leftSegment = c.dim('·'.repeat(SPAN_LEFT));
      midNode = c.dim('○');
    }

    let rightSegment = '';
    if (hasSeparateMain) {
      if (lane.mainStatus === 'success') {
        const mainCarry = isCarryForward(lane.mainDescription);
        rightSegment = mainCarry ? c.cyan(`${'┄'.repeat(SPAN_RIGHT)}●`) : c.green(`${'═'.repeat(SPAN_RIGHT)}●`);
      } else if (lane.mainStatus === 'failure' || lane.mainStatus === 'error') {
        if (!failingLanes.includes(lane.lane)) {
          failingLanes.push(lane.lane);
        }
        const half = Math.floor(SPAN_RIGHT / 2);
        rightSegment = c.red(`${'═'.repeat(half)}X${' '.repeat(SPAN_RIGHT - half - 1)}○`);
      } else if (mainRunning) {
        const half = Math.floor(SPAN_RIGHT / 2);
        rightSegment = c.yellow(`${'═'.repeat(half)}>${' '.repeat(SPAN_RIGHT - half - 1)}│`);
      } else {
        rightSegment = `${' '.repeat(SPAN_RIGHT)}${c.dim('│')}`;
      }
    }

    let badge: string;
    let detail: string;
    if (hasSeparateMain && lane.mainStatus === 'success') {
      badge = c.green('PASS ');
      detail = `@ ${mainShort} (feedback)`;
    } else if (hasSeparateMain && (lane.mainStatus === 'failure' || lane.mainStatus === 'error')) {
      badge = c.red('FAIL ');
      detail = `@ ${mainShort} ${lane.mainDescription || 'feedback failed'}`;
    } else if (mainRunning) {
      badge = c.yellow('FAST ');
      detail = `@ ${shortSha(lane.latestRun?.sha ?? null)} (#${lane.latestRun?.id})`;
    } else if (lane.checkpointStatus === 'success') {
      badge = carry ? c.cyan('CARRY') : c.green('PASS ');
      detail = carry ? `@ ${cpShort} (0 runners)` : `@ ${cpShort}`;
    } else if (lane.checkpointStatus === 'failure' || lane.checkpointStatus === 'error') {
      badge = c.red('FAIL ');
      detail = `@ ${cpShort} ${lane.description || 'failed'}`.slice(0, 48);
    } else if (cpRunning) {
      badge = c.yellow('RUN  ');
      detail = `@ ${cpShort} (#${lane.latestRun?.id})`;
    } else {
      badge = c.dim('WAIT ');
      detail = lane.latestRun ? `last #${lane.latestRun.id} ${lane.latestRun.conclusion ?? lane.latestRun.status}` : 'no runs yet';
    }

    lines.push(`  ${lane.lane.padEnd(7)} ${startNode}${leftSegment}${midNode}${rightSegment}  ${badge} ${c.dim(detail)}`);
  }

  lines.push(rule);
  lines.push(c.dim('Legend: ═══ tested  ┄┄┄ carried forward (0 runners)  > running  ● passed  X failed'));
  if (failingLanes.length > 0) {
    lines.push(`Next:   ${c.red(`just train-triage ${failingLanes[0]}`)}`);
  } else if (payload.mode === 'off' && !payload.checkpoint) {
    lines.push(`Next:   ${c.dim('gh variable set POST_MERGE_TRAIN --body shadow')}`);
  } else if (payload.hold) {
    lines.push(`Hold:   ${c.yellow('POST_MERGE_TRAIN_HOLD=true — last-green frozen')}`);
  }

  return `${lines.join('\n')}\n`;
}

async function fetchStatusPayload(token: string): Promise<TrainStatusPayload> {
  const [mainSha, lastGreenSha, checkpointSha, modeVar, holdVar] = await Promise.all([
    getRefSha(token, MAIN_BRANCH),
    getRefSha(token, LAST_GREEN_BRANCH),
    getRefSha(token, CHECKPOINT_BRANCH),
    getRepoVariable(token, 'POST_MERGE_TRAIN'),
    getRepoVariable(token, 'POST_MERGE_TRAIN_HOLD'),
  ]);
  if (!mainSha) {
    throw new Error(`Missing ${MAIN_BRANCH} on ${REPOSITORY}`);
  }

  const targetSha = checkpointSha ?? mainSha;
  const fetchMainStatuses = Boolean(checkpointSha && checkpointSha !== mainSha);

  const [lagCommits, cpAhead, mainAhead, cpStatuses, mainStatuses] = await Promise.all([
    commitsBetween(token, lastGreenSha, mainSha),
    commitsBetween(token, lastGreenSha, checkpointSha),
    commitsBetween(token, checkpointSha, mainSha),
    githubRest<CommitStatusEntry[]>(token, 'GET', `/repos/${REPOSITORY}/commits/${targetSha}/statuses?per_page=100`),
    fetchMainStatuses
      ? githubRest<CommitStatusEntry[]>(token, 'GET', `/repos/${REPOSITORY}/commits/${mainSha}/statuses?per_page=100`)
      : Promise.resolve(null),
  ]);

  const lanes: LaneStatusSnapshot[] = await Promise.all(
    LANES.map(async (lane) => {
      const cpStatus = (cpStatuses ?? []).find((s) => s.context === lane.context);
      const mainStatus = (mainStatuses ?? []).find((s) => s.context === lane.context);
      const runs = await githubRest<{ workflow_runs: WorkflowRunEntry[] }>(
        token,
        'GET',
        `/repos/${REPOSITORY}/actions/workflows/${lane.workflow}/runs?per_page=10`,
        undefined,
        { allow404: true },
      );
      const latest =
        (runs?.workflow_runs ?? []).find((r) => r.head_branch === MAIN_BRANCH || r.head_branch === CHECKPOINT_BRANCH) ?? null;
      return {
        lane: lane.name,
        context: lane.context,
        checkpointStatus: cpStatus?.state ?? 'pending',
        description: cpStatus?.description ?? '',
        mainStatus: mainStatus?.state ?? null,
        mainDescription: mainStatus?.description ?? '',
        latestRun: latest
          ? {
              id: latest.id,
              status: latest.status,
              conclusion: latest.conclusion,
              sha: latest.head_sha,
              branch: latest.head_branch,
              url: latest.html_url,
            }
          : null,
      };
    }),
  );

  return {
    repository: REPOSITORY,
    mode: modeVar || 'off',
    hold: holdVar === 'true',
    main: mainSha,
    lastGreen: lastGreenSha,
    checkpoint: checkpointSha,
    commitsBehindMain: lagCommits,
    checkpointAheadOfLastGreen: cpAhead,
    mainAheadOfCheckpoint: mainAhead,
    lanes,
  };
}

async function statusCommand(args: string[]): Promise<void> {
  const jsonOutput = args.includes('--json');
  const watchMode = args.includes('--watch');
  const useColor = Boolean(process.stdout.isTTY) && !process.env.NO_COLOR;
  const token = resolveToken();

  const renderOnce = async () => {
    const payload = await fetchStatusPayload(token);
    if (jsonOutput) {
      console.log(JSON.stringify(payload, null, 2));
      return;
    }
    if (watchMode && process.stdout.isTTY) {
      process.stdout.write('\x1b[2J\x1b[H');
    }
    process.stdout.write(renderTrainStatus(payload, useColor));
  };

  await renderOnce();
  if (!watchMode) {
    return;
  }
  while (true) {
    await new Promise((resolve) => setTimeout(resolve, 10_000));
    await renderOnce();
  }
}

async function triageCommand(laneArg?: string): Promise<void> {
  const token = resolveToken();
  const targetLanes = laneArg ? [laneByName(laneArg)] : [...LANES];
  const lastGreenSha = await getRefSha(token, LAST_GREEN_BRANCH);
  const reports: unknown[] = [];

  for (const lane of targetLanes) {
    const runs = await githubRest<{ workflow_runs: WorkflowRunEntry[] }>(
      token,
      'GET',
      `/repos/${REPOSITORY}/actions/workflows/${lane.workflow}/runs?per_page=10`,
      undefined,
      { allow404: true },
    );
    const completed = (runs?.workflow_runs ?? []).find(
      (r) => r.status === 'completed' && r.conclusion !== 'skipped',
    );
    if (!completed || completed.conclusion === 'success') {
      continue;
    }

    const jobsPage = await githubRest<{
      jobs: { id: number; name: string; status: string; conclusion: string | null; steps?: { name: string; conclusion: string | null }[] }[];
    }>(token, 'GET', `/repos/${REPOSITORY}/actions/runs/${completed.id}/attempts/${completed.run_attempt}/jobs?per_page=100`);
    const failedJobs = extractFailedJobs(jobsPage?.jobs ?? [], 'Report lane verdict');

    const lastPass = (runs?.workflow_runs ?? []).find((r) => r.status === 'completed' && r.conclusion === 'success');
    const baseSha = lastPass?.head_sha ?? lastGreenSha;
    const commits: CommitChangeInfo[] = [];

    if (baseSha && baseSha !== completed.head_sha) {
      const compare = await githubRest<{
        commits?: { sha: string; commit?: { message?: string; author?: { name?: string } }; author?: { login?: string } }[];
      }>(token, 'GET', `/repos/${REPOSITORY}/compare/${baseSha}...${completed.head_sha}?per_page=50`);
      for (const entry of (compare?.commits ?? []).slice(-20)) {
        const detail = await githubRest<{ files?: { filename: string }[] }>(
          token,
          'GET',
          `/repos/${REPOSITORY}/commits/${entry.sha}`,
        );
        const rawTitle = String(entry.commit?.message ?? '').split('\n')[0];
        const prMatch = /\s*\(#(\d+)\)$/.exec(rawTitle);
        commits.push({
          sha: entry.sha,
          title: rawTitle.replace(/\s*\(#\d+\)$/, ''),
          author: entry.author?.login ?? entry.commit?.author?.name ?? 'unknown',
          pr: prMatch ? Number(prMatch[1]) : null,
          files: (detail?.files ?? []).map((f) => f.filename),
        });
      }
    }

    const topSuspects = rankSuspects(commits, lane, [], failedJobs);
    reports.push({
      lane: lane.name,
      failing_sha: completed.head_sha,
      last_pass_sha: baseSha,
      run_id: completed.id,
      run_url: completed.html_url,
      failed_jobs: failedJobs,
      top_suspects: topSuspects.slice(0, 8),
      bisect_command: baseSha
        ? `just train-bisect ${lane.name} ${baseSha} ${completed.head_sha} <test-filter>`
        : null,
    });
  }

  console.log(JSON.stringify({ repository: REPOSITORY, failing_lanes: reports }, null, 2));
}

async function bisectCommand(args: string[]): Promise<void> {
  const [laneName, goodSha, badSha, testFilter] = args;
  if (!laneName || !isFullSha(goodSha) || !isFullSha(badSha) || !testFilter) {
    throw new Error('Usage: bisect <static|web|rust|e2e> <good-40-sha> <bad-40-sha> <test-filter>');
  }
  const lane = laneByName(laneName);
  const token = resolveToken();
  await githubRest(token, 'POST', `/repos/${REPOSITORY}/actions/workflows/train_bisect.yml/dispatches`, {
    ref: MAIN_BRANCH,
    inputs: {
      lane: lane.name,
      good_sha: goodSha,
      bad_sha: badSha,
      test_filter: testFilter,
    },
  });
  console.log(
    `Dispatched train_bisect.yml for lane=${lane.name} (${goodSha.slice(0, 7)}..${badSha.slice(0, 7)}) filter=${testFilter}`,
  );
  console.log(`Watch runs: https://github.com/${REPOSITORY}/actions/workflows/train_bisect.yml`);
}

if (import.meta.main) {
  const [command, ...rest] = process.argv.slice(2);
  (async () => {
    if (command === '--help' || command === '-h' || command === 'help') {
      console.log('Usage: post_merge_cli.ts <status [--json|--watch] | triage [lane] | bisect <lane> <good> <bad> <filter>>');
    } else if (command === 'status') {
      await statusCommand(rest);
    } else if (command === 'triage') {
      await triageCommand(rest[0]);
    } else if (command === 'bisect') {
      await bisectCommand(rest);
    } else {
      throw new Error('Expected command: status [--json|--watch] | triage [lane] | bisect <lane> <good> <bad> <filter>');
    }
  })().catch((err: unknown) => {
    console.error(err instanceof Error ? err.message : String(err));
    process.exitCode = 1;
  });
}
