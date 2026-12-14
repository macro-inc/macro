// Lane verdict reporter, suspect-commit ranker, and structured failure event
// broadcaster for the post-merge CI train.
//
// Runs at the end of every lane workflow (`train_static`, `train_web`,
// `train_rust`, `train_e2e`) and `train_bisect`. Posts the immutable
// `train/<lane>` commit status on the tested SHA, extracts exact failing tests
// and timeouts, ranks suspect commits by changed-path intersection, and
// broadcasts a machine-readable event (`macro.ci.lane_failed.v1` or
// `macro.ci.culprit_identified.v1`) to:
//   1. GitHub `repository_dispatch` (for GitHub Apps / event-bus bridges)
//   2. Optional HTTP webhook `POST_MERGE_EVENT_WEBHOOK_URL` (for repair agents)
//   3. Macro Alerts channel (concise human summary, deduplicated by signature)

import { appendFileSync, existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import {
  type CommitStatusEntry,
  LAST_GREEN_BRANCH,
  type LaneConfig,
  type LaneName,
  envRequired,
  githubRest,
  isFullSha,
  laneByName,
  pathsMatchGlobs,
} from './post_merge_lanes.ts';

export type FailedJobInfo = {
  name: string;
  step: string | null;
  conclusion: string;
};

export type FailedTestInfo = {
  name: string;
  file: string | null;
  excerpt: string | null;
};

export type CommitChangeInfo = {
  sha: string;
  title: string;
  author: string;
  pr: number | null;
  files: string[];
};

export type RankedSuspect = {
  sha: string;
  title: string;
  author: string;
  pr: number | null;
  score: number;
  matchedPaths: string[];
};

export type LaneFailedEvent = {
  schema: 'macro.ci.lane_failed.v1';
  event_id: string;
  timestamp: string;
  repository: string;
  lane: LaneName;
  mode: string;
  failing_sha: string;
  last_pass_sha: string | null;
  last_green_sha: string | null;
  run_id: number;
  run_attempt: number;
  run_url: string;
  signature: string;
  failed_jobs: FailedJobInfo[];
  failed_tests: FailedTestInfo[];
  suspect_range: {
    commit_count: number;
    compare_url: string | null;
    top_suspects: RankedSuspect[];
    commits: Omit<CommitChangeInfo, 'files'>[];
  };
  bisect_command: string | null;
};

export type CulpritIdentifiedEvent = {
  schema: 'macro.ci.culprit_identified.v1';
  event_id: string;
  timestamp: string;
  repository: string;
  lane: LaneName;
  good_sha: string;
  bad_sha: string;
  culprit_sha: string;
  culprit_parent_sha: string;
  culprit_title: string;
  culprit_author: string;
  culprit_pr: number | null;
  test_filter: string;
  compare_url: string;
  run_url: string;
};

const RED_CONCLUSIONS = new Set(['failure', 'timed_out', 'cancelled']);
const PR_SUFFIX = /\s*\(#(\d+)\)$/;
const MAX_EXCERPT_CHARS = 400;
const MAX_NAMED_ITEMS = 8;

type ApiJob = {
  id: number;
  name: string;
  status: string;
  conclusion: string | null;
  steps?: { name: string; conclusion: string | null }[];
};

function unescapeXml(text: string): string {
  return text
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
}

/**
 * Parse JUnit XML produced by Vitest, cargo-nextest, or Playwright into exact
 * test names, source files, and concise failure excerpts.
 */
export function parseJunitXml(xml: string): FailedTestInfo[] {
  const results: FailedTestInfo[] = [];
  for (const match of xml.matchAll(/<testcase\b([^>]*?)(\/>|>([\s\S]*?)<\/testcase>)/g)) {
    const body = match[3] ?? '';
    const failTag = /<(failure|error)\b([^>]*?)(\/>|>([\s\S]*?)<\/\1>)/.exec(body);
    if (!failTag) {
      continue;
    }
    const attr = (source: string, key: string) => {
      const found = new RegExp(`\\b${key}="([^"]*)"`).exec(source);
      return found ? unescapeXml(found[1]) : '';
    };
    const classname = attr(match[1], 'classname');
    const name = attr(match[1], 'name');
    const file = attr(match[1], 'file') || (classname.includes('/') || classname.endsWith('.ts') || classname.endsWith('.tsx') ? classname : '');
    const fullName = [classname, name].filter(Boolean).join(' ').trim() || 'unnamed test';
    const messageAttr = attr(failTag[2], 'message');
    const innerText = unescapeXml((failTag[4] ?? '').replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, '$1')).trim();
    const rawExcerpt = (messageAttr || innerText).replace(/\s+/g, ' ').trim();
    results.push({
      name: fullName,
      file: file || null,
      excerpt: rawExcerpt ? rawExcerpt.slice(0, MAX_EXCERPT_CHARS) : null,
    });
  }
  return results;
}

function collectXmlFiles(dir: string): string[] {
  if (!existsSync(dir)) {
    return [];
  }
  const files: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = `${dir}/${entry}`;
    if (statSync(full).isDirectory()) {
      files.push(...collectXmlFiles(full));
    } else if (entry.endsWith('.xml')) {
      files.push(full);
    }
  }
  return files;
}

export function readFailedTestsFromDir(dir: string): FailedTestInfo[] {
  const seen = new Set<string>();
  const failed: FailedTestInfo[] = [];
  for (const file of collectXmlFiles(dir)) {
    for (const item of parseJunitXml(readFileSync(file, 'utf8'))) {
      if (!seen.has(item.name)) {
        seen.add(item.name);
        failed.push(item);
      }
    }
  }
  return failed;
}

/**
 * Extract failed or timed-out jobs from the run's job list, excluding the
 * reporter job itself.
 */
export function extractFailedJobs(jobs: readonly ApiJob[], reporterJobName: string): FailedJobInfo[] {
  return jobs
    .filter((job) => job.name !== reporterJobName && job.status === 'completed' && RED_CONCLUSIONS.has(job.conclusion ?? ''))
    .sort((a, b) => a.id - b.id)
    .map((job) => ({
      name: job.name,
      step: job.steps?.find((s) => RED_CONCLUSIONS.has(s.conclusion ?? ''))?.name ?? null,
      conclusion: job.conclusion ?? 'failure',
    }));
}

/**
 * Derive searchable path/package tokens from failing test names and files
 * (e.g. `apps/web/src/features/crm/...` -> `features/crm`, `cloud_storage::sync::foo` -> `cloud_storage`, `sync`).
 */
export function extractFailureHints(tests: readonly FailedTestInfo[], jobs: readonly FailedJobInfo[]): string[] {
  const hints = new Set<string>();
  for (const test of tests) {
    if (test.file) {
      hints.add(test.file);
      const dir = test.file.split('/').slice(0, -1).join('/');
      if (dir) {
        hints.add(dir);
      }
      const featureMatch = /(?:features|components|crates|services|packages)\/[^/]+(?:\/[^/]+)?/.exec(test.file);
      if (featureMatch) {
        hints.add(featureMatch[0]);
      }
    }
    // Rust nextest classname format: `<crate>::<module>` or `<crate> <test>`.
    const crateMatch = /^([a-z][a-z0-9_]{2,})(?:::|\s|$)/.exec(test.name);
    if (crateMatch) {
      hints.add(crateMatch[1]);
    }
    const specMatch = /([a-z0-9_-]+)\.(?:spec|test|browser\.e2e)\.tsx?/.exec(test.name);
    if (specMatch) {
      hints.add(specMatch[1]);
    }
  }
  for (const job of jobs) {
    if (/pptx|presentation/i.test(job.name)) {
      hints.add('pptx');
    }
    if (/functional/i.test(job.name)) {
      hints.add('functional');
    }
  }
  return [...hints];
}

/**
 * Rank commits in the suspect range by how directly their changed files
 * intersect the failing tests and the lane's input globs.
 */
export function rankSuspects(
  commits: readonly CommitChangeInfo[],
  lane: LaneConfig,
  failedTests: readonly FailedTestInfo[],
  failedJobs: readonly FailedJobInfo[],
): RankedSuspect[] {
  const hints = extractFailureHints(failedTests, failedJobs);
  const ranked: RankedSuspect[] = [];

  for (const commit of commits) {
    const matchedPaths = new Set<string>();
    let score = 0;

    for (const file of commit.files) {
      const inLane = pathsMatchGlobs([file], lane.paths);
      if (inLane) {
        score += 2;
      }
      for (const hint of hints) {
        if (file === hint || file.includes(hint)) {
          score += 10;
          matchedPaths.add(file);
        }
      }
    }

    if (score === 0) {
      continue;
    }

    ranked.push({
      sha: commit.sha,
      title: commit.title,
      author: commit.author,
      pr: commit.pr,
      score,
      matchedPaths: [...matchedPaths].slice(0, 6),
    });
  }

  return ranked.sort((a, b) => b.score - a.score);
}

/**
 * Stable failure signature used to deduplicate alerts across consecutive runs
 * while immediately alerting on any *new* failing test or job.
 */
export function failureSignature(lane: LaneName, jobs: readonly FailedJobInfo[], tests: readonly FailedTestInfo[]): string {
  if (tests.length > 0) {
    const names = [...tests].map((t) => t.name).sort().slice(0, 10);
    return `${lane}:tests:${names.join('|')}`;
  }
  const jobKeys = [...jobs].map((j) => `${j.name}:${j.step ?? ''}:${j.conclusion}`).sort();
  return `${lane}:jobs:${jobKeys.join('|')}`;
}

export function formatAlertMarkdown(event: LaneFailedEvent): string {
  const short = (sha: string) => sha.slice(0, 7);
  const lines: string[] = [
    `🚨 **Main train \`${event.lane}\` failed** at \`${short(event.failing_sha)}\` (${event.mode})`,
  ];

  const jobList = event.failed_jobs
    .slice(0, MAX_NAMED_ITEMS)
    .map((j) => (j.step ? `${j.name} (${j.conclusion} at "${j.step}")` : `${j.name} (${j.conclusion})`))
    .join('; ');
  if (jobList) {
    lines.push(`Failed jobs: ${jobList}`);
  }

  if (event.failed_tests.length > 0) {
    const shown = event.failed_tests
      .slice(0, MAX_NAMED_ITEMS)
      .map((t) => `\`${t.name.replace(/`/g, "'")}\``)
      .join(', ');
    const more = event.failed_tests.length > MAX_NAMED_ITEMS ? ` and ${event.failed_tests.length - MAX_NAMED_ITEMS} more` : '';
    lines.push(`Failed tests (${event.failed_tests.length}): ${shown}${more}`);
  }

  if (event.suspect_range.top_suspects.length > 0) {
    lines.push('Likely suspect commits:');
    for (const s of event.suspect_range.top_suspects.slice(0, 5)) {
      const pr = s.pr ? ` ([#${s.pr}](https://github.com/${event.repository}/pull/${s.pr}))` : '';
      lines.push(`- \`${short(s.sha)}\` ${s.title}${pr} by ${s.author}`);
    }
  } else if (event.suspect_range.commits.length > 0) {
    lines.push(`Suspect range (${event.suspect_range.commit_count} commits):`);
    for (const c of event.suspect_range.commits.slice(-5).reverse()) {
      const pr = c.pr ? ` ([#${c.pr}](https://github.com/${event.repository}/pull/${c.pr}))` : '';
      lines.push(`- \`${short(c.sha)}\` ${c.title}${pr} by ${c.author}`);
    }
  }

  const links = [`[Run](${event.run_url})`];
  if (event.suspect_range.compare_url) {
    links.push(`[Compare](${event.suspect_range.compare_url})`);
  }
  if (event.bisect_command) {
    lines.push(`Bisect: \`${event.bisect_command}\``);
  }
  lines.push(links.join(' · '));
  return lines.join('\n');
}

export function formatCulpritMarkdown(event: CulpritIdentifiedEvent): string {
  const short = (sha: string) => sha.slice(0, 7);
  const pr = event.culprit_pr ? ` ([#${event.culprit_pr}](https://github.com/${event.repository}/pull/${event.culprit_pr}))` : '';
  return [
    `🎯 **Culprit identified for \`${event.lane}\`**: \`${short(event.culprit_sha)}\` ${event.culprit_title}${pr} by ${event.culprit_author}`,
    `Filter: \`${event.test_filter}\``,
    `[Diff](${event.compare_url}) · [Bisect run](${event.run_url})`,
  ].join('\n');
}

async function fetchSuspectCommits(
  token: string,
  repo: string,
  baseSha: string | null,
  headSha: string,
): Promise<{ total: number; commits: CommitChangeInfo[] }> {
  if (!baseSha || baseSha === headSha) {
    const single = await githubRest<{
      sha: string;
      commit?: { message?: string; author?: { name?: string } };
      author?: { login?: string };
      files?: { filename: string }[];
    }>(token, 'GET', `/repos/${repo}/commits/${headSha}`);
    if (!single) {
      return { total: 0, commits: [] };
    }
    const title = String(single.commit?.message ?? '').split('\n')[0];
    const prMatch = PR_SUFFIX.exec(title);
    return {
      total: 1,
      commits: [
        {
          sha: single.sha,
          title: title.replace(PR_SUFFIX, ''),
          author: single.author?.login ?? single.commit?.author?.name ?? 'unknown',
          pr: prMatch ? Number(prMatch[1]) : null,
          files: (single.files ?? []).map((f) => f.filename),
        },
      ],
    };
  }

  const compare = await githubRest<{
    total_commits?: number;
    commits?: {
      sha: string;
      commit?: { message?: string; author?: { name?: string } };
      author?: { login?: string };
    }[];
  }>(token, 'GET', `/repos/${repo}/compare/${baseSha}...${headSha}?per_page=100`);

  const raw = compare?.commits ?? [];
  const total = compare?.total_commits ?? raw.length;
  // Fetch per-commit file lists for the newest 25 commits to score suspects
  // while keeping API usage bounded under heavy bursts.
  const sampled = raw.slice(-25);
  const commits = await Promise.all(
    sampled.map(async (entry): Promise<CommitChangeInfo> => {
      const title = String(entry.commit?.message ?? '').split('\n')[0];
      const prMatch = PR_SUFFIX.exec(title);
      let files: string[] = [];
      try {
        const detail = await githubRest<{ files?: { filename: string }[] }>(
          token,
          'GET',
          `/repos/${repo}/commits/${entry.sha}`,
        );
        files = (detail?.files ?? []).map((f) => f.filename);
      } catch {
        // Degrade gracefully if an individual commit lookup fails.
      }
      return {
        sha: entry.sha,
        title: title.replace(PR_SUFFIX, ''),
        author: entry.author?.login ?? entry.commit?.author?.name ?? 'unknown',
        pr: prMatch ? Number(prMatch[1]) : null,
        files,
      };
    }),
  );

  return { total, commits };
}

async function postJsonWebhook(url: string, bearerToken: string | undefined, payload: unknown): Promise<void> {
  const response = await fetch(url, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      ...(bearerToken ? { authorization: `Bearer ${bearerToken}` } : {}),
    },
    body: JSON.stringify(payload),
  });
  if (!response.ok) {
    console.warn(`Event webhook POST ${url} failed: HTTP ${response.status} ${await response.text()}`);
  }
}

async function postMacroAlert(webhookUrl: string, botToken: string, content: string): Promise<void> {
  const response = await fetch(webhookUrl, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      'x-macro-channel-bot-token': botToken,
    },
    body: JSON.stringify({ content }),
  });
  if (!response.ok) {
    console.warn(`Macro Alerts POST failed: HTTP ${response.status} ${await response.text()}`);
  }
}

async function broadcastEvent(
  token: string,
  repo: string,
  eventType: 'ci-lane-failed' | 'ci-culprit-identified',
  payload: LaneFailedEvent | CulpritIdentifiedEvent,
  markdown: string,
  sendMacroAlert: boolean,
): Promise<void> {
  // 1. GitHub repository_dispatch (best-effort: requires contents:write).
  try {
    await githubRest(token, 'POST', `/repos/${repo}/dispatches`, {
      event_type: eventType,
      client_payload: payload,
    });
  } catch (err) {
    console.warn(`repository_dispatch (${eventType}) skipped/failed: ${String(err)}`);
  }

  // 2. Configurable agent / event-bus webhook.
  const eventWebhook = process.env.POST_MERGE_EVENT_WEBHOOK_URL;
  if (eventWebhook) {
    await postJsonWebhook(eventWebhook, process.env.POST_MERGE_EVENT_WEBHOOK_TOKEN || undefined, payload);
  }

  // 3. Macro Alerts human summary channel.
  const alertsUrl = process.env.MACRO_BUILD_ALERT_WEBHOOK_URL;
  const alertsToken = process.env.MACRO_BUILD_ALERT_BOT_TOKEN;
  if (sendMacroAlert && alertsUrl && alertsToken) {
    await postMacroAlert(alertsUrl, alertsToken, markdown);
  }
}

async function fetchRunJobs(token: string, repo: string, runId: number, runAttempt: number): Promise<ApiJob[]> {
  const jobs: ApiJob[] = [];
  for (let page = 1; ; page++) {
    const data = await githubRest<{ jobs: ApiJob[] }>(
      token,
      'GET',
      `/repos/${repo}/actions/runs/${runId}/attempts/${runAttempt}/jobs?per_page=100&page=${page}`,
    );
    const batch = data?.jobs ?? [];
    jobs.push(...batch);
    if (batch.length < 100) {
      break;
    }
  }
  return jobs;
}

export async function reportLane(): Promise<void> {
  const repo = envRequired('GITHUB_REPOSITORY');
  const token = envRequired('GH_TOKEN');
  const lane = laneByName(envRequired('TRAIN_LANE'));
  // Always attach the immutable verdict to GITHUB_SHA — the exact commit this
  // workflow checked out and executed. If a ref moved between dispatch and
  // checkout (possible for mode=feedback on main), we record truthfully on the
  // tested SHA rather than lying about an untested PINNED_SHA.
  const sha = envRequired('GITHUB_SHA');
  if (isFullSha(process.env.PINNED_SHA) && process.env.PINNED_SHA !== sha) {
    console.log(
      `Note: ref advanced from dispatched ${process.env.PINNED_SHA.slice(0, 12)} to checked-out ${sha.slice(0, 12)}; recording verdict on ${sha.slice(0, 12)}.`,
    );
  }
  const baseSha = isFullSha(process.env.LANE_BASE_SHA) ? process.env.LANE_BASE_SHA : null;
  const mode = process.env.TRAIN_MODE || 'checkpoint';
  const runId = Number(envRequired('GITHUB_RUN_ID'));
  const runAttempt = Number(process.env.GITHUB_RUN_ATTEMPT || '1');
  const reporterJob = process.env.REPORTER_JOB_NAME || 'Report lane verdict';
  const reportsDir = process.env.LANE_REPORTS_DIR || '';
  const runUrl = `${process.env.GITHUB_SERVER_URL ?? 'https://github.com'}/${repo}/actions/runs/${runId}/attempts/${runAttempt}`;

  const jobs = await fetchRunJobs(token, repo, runId, runAttempt);
  const failedJobs = extractFailedJobs(jobs, reporterJob);
  const failedTests = reportsDir ? readFailedTestsFromDir(reportsDir) : [];
  const isFailed = failedJobs.length > 0 || failedTests.length > 0;

  if (!isFailed) {
    await githubRest(token, 'POST', `/repos/${repo}/statuses/${sha}`, {
      state: 'success',
      context: lane.context,
      description: `Passed (${mode}) on ${sha.slice(0, 7)}`,
      target_url: runUrl,
    });
    const summary = `## \`${lane.context}\` passed on \`${sha.slice(0, 12)}\` (${mode})\n`;
    console.log(summary);
    if (process.env.GITHUB_STEP_SUMMARY) {
      appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary);
    }
    return;
  }

  const signature = failureSignature(lane.name, failedJobs, failedTests);
  const statusDesc = `Failed (${failedTests.length > 0 ? `${failedTests.length} test(s)` : `${failedJobs.length} job(s)`}) [${signature.slice(0, 80)}]`;
  await githubRest(token, 'POST', `/repos/${repo}/statuses/${sha}`, {
    state: 'failure',
    context: lane.context,
    description: statusDesc.slice(0, 140),
    target_url: runUrl,
  });

  // Deduplicate Macro Alerts against the lane's previous completed run so
  // repeated failures across multi-commit checkpoints don't spam humans, while
  // any new failing test/job or post-recovery regression alerts immediately.
  // Structured machine events (repository_dispatch + webhook) always emit.
  let duplicateAlert = false;
  try {
    const recent = await githubRest<{
      workflow_runs: { id: number; head_sha: string; status: string; conclusion: string | null }[];
    }>(token, 'GET', `/repos/${repo}/actions/workflows/${lane.workflow}/runs?per_page=10`);
    const prevRun = (recent?.workflow_runs ?? []).find(
      (r) =>
        r.id !== runId &&
        r.status === 'completed' &&
        r.conclusion !== 'skipped' &&
        r.conclusion !== 'cancelled',
    );
    if (prevRun && isFullSha(prevRun.head_sha)) {
      const prevStatuses =
        (await githubRest<CommitStatusEntry[]>(token, 'GET', `/repos/${repo}/commits/${prevRun.head_sha}/statuses?per_page=100`)) ??
        [];
      const prior = prevStatuses.find((s) => s.context === lane.context);
      if (prior?.state === 'failure' && prior.description?.includes(signature.slice(0, 80))) {
        duplicateAlert = true;
      }
    }
  } catch {
    // Never drop an alert due to dedup lookup error.
  }

  const lastGreenRef = await githubRest<{ object?: { sha?: string } }>(
    token,
    'GET',
    `/repos/${repo}/git/ref/heads/${LAST_GREEN_BRANCH}`,
    undefined,
    { allow404: true },
  );
  const lastGreenSha = isFullSha(lastGreenRef?.object?.sha) ? lastGreenRef.object.sha : null;
  const effectiveBase = baseSha ?? lastGreenSha;
  const range = await fetchSuspectCommits(token, repo, effectiveBase, sha);
  const topSuspects = rankSuspects(range.commits, lane, failedTests, failedJobs);
  const firstTestFilter = failedTests[0]?.file ?? failedTests[0]?.name ?? '';
  const bisectCommand =
    effectiveBase && firstTestFilter
      ? `gh workflow run train_bisect.yml -f lane=${lane.name} -f good_sha=${effectiveBase} -f bad_sha=${sha} -f test_filter=${JSON.stringify(firstTestFilter)}`
      : null;

  const event: LaneFailedEvent = {
    schema: 'macro.ci.lane_failed.v1',
    event_id: `${lane.name}-${runId}-${runAttempt}`,
    timestamp: new Date().toISOString(),
    repository: repo,
    lane: lane.name,
    mode,
    failing_sha: sha,
    last_pass_sha: effectiveBase,
    last_green_sha: lastGreenSha,
    run_id: runId,
    run_attempt: runAttempt,
    run_url: runUrl,
    signature,
    failed_jobs: failedJobs,
    failed_tests: failedTests.slice(0, 25),
    suspect_range: {
      commit_count: range.total,
      compare_url: effectiveBase ? `https://github.com/${repo}/compare/${effectiveBase}...${sha}` : null,
      top_suspects: topSuspects.slice(0, 10),
      commits: range.commits.map(({ sha: cSha, title, author, pr }) => ({ sha: cSha, title, author, pr })),
    },
    bisect_command: bisectCommand,
  };

  const markdown = formatAlertMarkdown(event);
  await broadcastEvent(token, repo, 'ci-lane-failed', event, markdown, !duplicateAlert);

  const summary = `${markdown}\n\n\`\`\`json\n${JSON.stringify(event, null, 2)}\n\`\`\`\n`;
  console.log(summary);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary);
  }
  if (failedJobs.length === 0 && failedTests.length > 0) {
    process.exitCode = 1;
  }
}

export async function reportBisectResult(): Promise<void> {
  const repo = envRequired('GITHUB_REPOSITORY');
  const token = envRequired('GH_TOKEN');
  const lane = laneByName(envRequired('TRAIN_LANE'));
  const goodSha = envRequired('BISECT_GOOD_SHA');
  const badSha = envRequired('BISECT_BAD_SHA');
  const culpritSha = envRequired('BISECT_CULPRIT_SHA');
  const parentSha = envRequired('BISECT_PARENT_SHA');
  const testFilter = envRequired('BISECT_TEST_FILTER');
  const runId = Number(envRequired('GITHUB_RUN_ID'));
  const runUrl = `${process.env.GITHUB_SERVER_URL ?? 'https://github.com'}/${repo}/actions/runs/${runId}`;

  const commit = await githubRest<{
    commit?: { message?: string; author?: { name?: string } };
    author?: { login?: string };
  }>(token, 'GET', `/repos/${repo}/commits/${culpritSha}`);
  const rawTitle = String(commit?.commit?.message ?? '').split('\n')[0];
  const prMatch = PR_SUFFIX.exec(rawTitle);

  const event: CulpritIdentifiedEvent = {
    schema: 'macro.ci.culprit_identified.v1',
    event_id: `bisect-${lane.name}-${runId}`,
    timestamp: new Date().toISOString(),
    repository: repo,
    lane: lane.name,
    good_sha: goodSha,
    bad_sha: badSha,
    culprit_sha: culpritSha,
    culprit_parent_sha: parentSha,
    culprit_title: rawTitle.replace(PR_SUFFIX, ''),
    culprit_author: commit?.author?.login ?? commit?.commit?.author?.name ?? 'unknown',
    culprit_pr: prMatch ? Number(prMatch[1]) : null,
    test_filter: testFilter,
    compare_url: `https://github.com/${repo}/compare/${parentSha}...${culpritSha}`,
    run_url: runUrl,
  };

  const markdown = formatCulpritMarkdown(event);
  await broadcastEvent(token, repo, 'ci-culprit-identified', event, markdown, true);

  const summary = `${markdown}\n\n\`\`\`json\n${JSON.stringify(event, null, 2)}\n\`\`\`\n`;
  console.log(summary);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, summary);
  }
  if (failedJobs.length === 0 && failedTests.length > 0) {
    process.exitCode = 1;
  }
}

export async function main(): Promise<void> {
  if (process.env.REPORT_MODE === 'bisect') {
    await reportBisectResult();
  } else {
    await reportLane();
  }
}
