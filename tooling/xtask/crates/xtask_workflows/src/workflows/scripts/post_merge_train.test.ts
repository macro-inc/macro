import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { renderTrainStatus } from './post_merge_cli.ts';
import {
  type AncestryResult,
  type CoordinatorApi,
  type CoordinatorConfig,
  reconcile,
} from './post_merge_coordinator.ts';
import {
  CHECKPOINT_BRANCH,
  type CommitStatusEntry,
  LANES,
  LAST_GREEN_BRANCH,
  MAIN_BRANCH,
  type WorkflowRunEntry,
  globMatchesPath,
  laneByName,
  pathsMatchGlobs,
} from './post_merge_lanes.ts';
import {
  extractFailedJobs,
  failureSignature,
  formatAlertMarkdown,
  formatCulpritMarkdown,
  parseJunitXml,
  rankSuspects,
  reportBisectResult,
} from './post_merge_report.ts';

const sha = (n: number) => n.toString(16).padStart(40, '0');

type FakeState = {
  /** Oldest-to-newest linear commit history on `main`. */
  commits: string[];
  /** Files changed in each commit (relative to its parent). */
  filesByCommit: Map<string, string[]>;
  refs: Map<string, string>;
  statuses: Map<string, CommitStatusEntry[]>;
  runs: Map<string, WorkflowRunEntry[]>;
  dispatches: { workflow: string; ref: string; inputs: { sha: string; base: string; mode: string } }[];
  lastGreenUpdates: { before: string | null; after: string }[];
  checkpointUpdates: { before: string | null; after: string }[];
};

function makeFakeApi(state: FakeState): CoordinatorApi {
  const indexOf = (commit: string) => state.commits.indexOf(commit);
  return {
    async getRepoNodeId() {
      return 'R_test';
    },
    async getBranchSha(branch) {
      return state.refs.get(branch) ?? null;
    },
    async getFirstParentHistory(tipSha, count) {
      const idx = indexOf(tipSha);
      if (idx < 0) return [];
      return state.commits.slice(Math.max(0, idx - count + 1), idx + 1).reverse();
    },
    async compareAncestry(baseSha, headSha): Promise<AncestryResult> {
      if (baseSha === headSha) return { status: 'identical', aheadBy: 0 };
      const b = indexOf(baseSha);
      const h = indexOf(headSha);
      if (b < 0 || h < 0) return { status: 'diverged', aheadBy: 0 };
      if (h > b) return { status: 'ahead', aheadBy: h - b };
      return { status: 'behind', aheadBy: 0 };
    },
    async getCommitStatuses(commit) {
      return [...(state.statuses.get(commit) ?? [])];
    },
    async postCommitStatus(commit, context, statusState, description, targetUrl) {
      const list = state.statuses.get(commit) ?? [];
      list.unshift({ context, state: statusState, description, target_url: targetUrl ?? null });
      state.statuses.set(commit, list);
    },
    async listLaneRuns(workflow, opts) {
      const all = state.runs.get(workflow) ?? [];
      return all.filter((run) => {
        if (opts?.headSha && run.head_sha !== opts.headSha) return false;
        if (opts?.branch && run.head_branch !== opts.branch) return false;
        return true;
      });
    },
    async hasMatchingChanges(baseSha, headSha, globs) {
      const b = indexOf(baseSha);
      const h = indexOf(headSha);
      if (b < 0 || h < 0 || h <= b) return true;
      const changed: string[] = [];
      for (let i = b + 1; i <= h; i++) {
        changed.push(...(state.filesByCommit.get(state.commits[i]) ?? []));
      }
      return pathsMatchGlobs(changed, globs);
    },
    async dispatchLane(workflow, ref, inputs) {
      state.dispatches.push({ workflow, ref, inputs });
    },
    async advanceCheckpointRef(before, after) {
      state.checkpointUpdates.push({ before, after });
      state.refs.set(CHECKPOINT_BRANCH, after);
    },
    async advanceLastGreenRef(before, after) {
      const actual = state.refs.get(LAST_GREEN_BRANCH) ?? null;
      assert.equal(actual, before, 'CAS beforeOid mismatch on last-green');
      state.lastGreenUpdates.push({ before, after });
      state.refs.set(LAST_GREEN_BRANCH, after);
    },
  };
}

function emptyState(commitCount: number): FakeState {
  const commits = Array.from({ length: commitCount }, (_, i) => sha(i + 1));
  return {
    commits,
    filesByCommit: new Map(),
    refs: new Map([[MAIN_BRANCH, commits[commits.length - 1]]]),
    statuses: new Map(),
    runs: new Map(),
    dispatches: [],
    lastGreenUpdates: [],
    checkpointUpdates: [],
  };
}

const baseConfig: CoordinatorConfig = {
  nowMs: Date.parse('2026-12-14T20:00:00Z'),
  holdLastGreen: false,
  forceFull: false,
  historyWindow: 100,
};

describe('post-merge coordinator state machine', () => {
  it('bootstraps train/checkpoint and dispatches all 4 lanes on first run', async () => {
    const state = emptyState(3);
    const result = await reconcile(makeFakeApi(state), baseConfig);

    assert.equal(result.checkpointSha, sha(3));
    assert.equal(result.checkpointState, 'running');
    assert.equal(result.promoted, false);
    assert.equal(state.refs.get(CHECKPOINT_BRANCH), sha(3));
    assert.deepEqual(
      state.dispatches.map((d) => [d.workflow, d.ref, d.inputs.sha, d.inputs.mode]),
      [
        ['train_static.yml', CHECKPOINT_BRANCH, sha(3), 'checkpoint'],
        ['train_web.yml', CHECKPOINT_BRANCH, sha(3), 'checkpoint'],
        ['train_rust.yml', CHECKPOINT_BRANCH, sha(3), 'checkpoint'],
        ['train_e2e.yml', CHECKPOINT_BRANCH, sha(3), 'checkpoint'],
      ],
    );
  });

  it('recovers cleanly from a mid-dispatch crash without double-dispatching active lanes', async () => {
    const state = emptyState(3);
    state.refs.set(CHECKPOINT_BRANCH, sha(3));
    state.statuses.set(sha(3), [{ context: 'train/static', state: 'success', description: 'ok', target_url: null }]);
    state.runs.set('train_web.yml', [
      {
        id: 10,
        run_number: 1,
        run_attempt: 1,
        head_sha: sha(3),
        head_branch: CHECKPOINT_BRANCH,
        event: 'workflow_dispatch',
        status: 'in_progress',
        conclusion: null,
        created_at: '2026-12-14T19:58:00Z',
        updated_at: '2026-12-14T19:59:00Z',
        html_url: 'https://example.test/10',
        path: '.github/workflows/train_web.yml',
      },
    ]);

    const result = await reconcile(makeFakeApi(state), baseConfig);
    assert.equal(result.checkpointState, 'running');
    assert.deepEqual(
      state.dispatches.map((d) => d.workflow),
      ['train_rust.yml', 'train_e2e.yml'],
    );
  });

  it('carries forward unaffected lanes with zero runners and immediately promotes docs-only commits', async () => {
    const state = emptyState(4);
    state.refs.set(LAST_GREEN_BRANCH, sha(3));
    state.refs.set(CHECKPOINT_BRANCH, sha(3));
    state.statuses.set(
      sha(3),
      LANES.map((l) => ({ context: l.context, state: 'success' as const, description: 'ok', target_url: null })),
    );
    // Commit 4 touches only README.md — zero lane inputs changed!
    state.filesByCommit.set(sha(4), ['README.md']);

    const result = await reconcile(makeFakeApi(state), baseConfig);

    assert.equal(result.rolledToMain, true);
    assert.equal(result.checkpointSha, sha(4));
    assert.equal(result.promoted, true);
    assert.equal(result.lastGreenAfter, sha(4));
    assert.equal(state.dispatches.length, 0, 'zero runners dispatched for docs-only commit');
    assert.deepEqual(state.lastGreenUpdates, [{ before: sha(3), after: sha(4) }]);
  });

  it('carries forward rust on a web-only fix-forward without re-running rust', async () => {
    const state = emptyState(5);
    state.refs.set(LAST_GREEN_BRANCH, sha(2));
    state.refs.set(CHECKPOINT_BRANCH, sha(4));
    // At sha(4): static, rust, e2e passed, web failed.
    state.statuses.set(sha(4), [
      { context: 'train/static', state: 'success', description: 'ok', target_url: null },
      { context: 'train/web', state: 'failure', description: 'failed', target_url: null },
      { context: 'train/rust', state: 'success', description: 'ok', target_url: null },
      { context: 'train/e2e', state: 'success', description: 'ok', target_url: null },
    ]);
    // Commit 5 is a web-only fix-forward.
    state.filesByCommit.set(sha(5), ['apps/web/src/features/crm/List.tsx']);

    const result = await reconcile(makeFakeApi(state), baseConfig);

    assert.equal(result.rolledToMain, true);
    assert.equal(result.checkpointSha, sha(5));
    assert.equal(result.promoted, false);
    assert.equal(state.refs.get(LAST_GREEN_BRANCH), sha(2), 'last-green stays put until web passes');
    // Rust carries forward from sha(4) with zero diff; only static, web, e2e dispatch!
    assert.deepEqual(
      state.dispatches.map((d) => d.workflow),
      ['train_static.yml', 'train_web.yml', 'train_e2e.yml'],
    );
    const rustStatus = state.statuses.get(sha(5))?.find((s) => s.context === 'train/rust');
    assert.equal(rustStatus?.state, 'success');
    assert.match(rustStatus?.description ?? '', /Carry-forward/);
  });

  it('reuses fast-feedback passes on main when train/checkpoint rolls forward', async () => {
    const state = emptyState(8);
    state.refs.set(LAST_GREEN_BRANCH, sha(2));
    state.refs.set(CHECKPOINT_BRANCH, sha(2));
    // At sha(2): static & web done, rust & e2e still running.
    state.statuses.set(sha(2), [
      { context: 'train/static', state: 'success', description: 'ok', target_url: null },
      { context: 'train/web', state: 'success', description: 'ok', target_url: null },
    ]);
    for (const wf of ['train_rust.yml', 'train_e2e.yml']) {
      state.runs.set(wf, [
        {
          id: 99,
          run_number: 1,
          run_attempt: 1,
          head_sha: sha(2),
          head_branch: CHECKPOINT_BRANCH,
          event: 'workflow_dispatch',
          status: 'in_progress',
          conclusion: null,
          created_at: '2026-12-14T19:50:00Z',
          updated_at: '2026-12-14T19:55:00Z',
          html_url: 'https://example.test/99',
          path: `.github/workflows/${wf}`,
        },
      ]);
    }
    for (let i = 3; i <= 8; i++) {
      state.filesByCommit.set(sha(i), ['apps/web/src/components/Button.tsx']);
    }

    // Tick 1: rust/e2e still running -> fast feedback dispatches static and web on main (sha(8)).
    const tick1 = await reconcile(makeFakeApi(state), baseConfig);
    assert.equal(tick1.checkpointState, 'running');
    assert.deepEqual(
      state.dispatches.map((d) => [d.workflow, d.ref, d.inputs.mode]),
      [
        ['train_static.yml', MAIN_BRANCH, 'feedback'],
        ['train_web.yml', MAIN_BRANCH, 'feedback'],
      ],
    );

    // Suppose fast feedback passes on sha(8) AND rust/e2e finish on sha(2).
    state.dispatches.length = 0;
    state.runs.clear();
    state.statuses.get(sha(2))?.push(
      { context: 'train/rust', state: 'success', description: 'ok', target_url: null },
      { context: 'train/e2e', state: 'success', description: 'ok', target_url: null },
    );
    state.statuses.set(sha(8), [
      { context: 'train/static', state: 'success', description: 'feedback ok', target_url: null },
      { context: 'train/web', state: 'success', description: 'feedback ok', target_url: null },
    ]);

    // Tick 2: checkpoint rolls to sha(8), REUSES static & web passes, carries forward rust,
    // and ONLY dispatches e2e!
    const tick2 = await reconcile(makeFakeApi(state), baseConfig);
    assert.equal(tick2.rolledToMain, true);
    assert.equal(tick2.checkpointSha, sha(8));
    assert.deepEqual(
      state.dispatches.map((d) => d.workflow),
      ['train_e2e.yml'],
    );
  });

  it('self-heals a crashed lane run that never posted a status so the checkpoint never wedges', async () => {
    const state = emptyState(4);
    state.refs.set(CHECKPOINT_BRANCH, sha(3));
    state.statuses.set(sha(3), [
      { context: 'train/static', state: 'success', description: 'ok', target_url: null },
      { context: 'train/web', state: 'success', description: 'ok', target_url: null },
      { context: 'train/e2e', state: 'success', description: 'ok', target_url: null },
    ]);
    state.runs.set('train_rust.yml', [
      {
        id: 500,
        run_number: 5,
        run_attempt: 1,
        head_sha: sha(3),
        head_branch: CHECKPOINT_BRANCH,
        event: 'workflow_dispatch',
        status: 'completed',
        conclusion: 'timed_out',
        created_at: '2026-12-14T19:00:00Z',
        updated_at: '2026-12-14T19:45:00Z',
        html_url: 'https://example.test/500',
        path: '.github/workflows/train_rust.yml',
      },
    ]);
    state.filesByCommit.set(sha(4), ['crates/foo/src/lib.rs']);

    const result = await reconcile(makeFakeApi(state), baseConfig);
    assert.equal(state.statuses.get(sha(3))?.find((s) => s.context === 'train/rust')?.state, 'failure');
    assert.equal(result.rolledToMain, true);
    assert.equal(result.checkpointSha, sha(4));
  });

  it('honors POST_MERGE_TRAIN_HOLD without stopping CI lanes', async () => {
    const state = emptyState(3);
    state.refs.set(LAST_GREEN_BRANCH, sha(2));
    state.refs.set(CHECKPOINT_BRANCH, sha(3));
    state.statuses.set(
      sha(3),
      LANES.map((l) => ({ context: l.context, state: 'success' as const, description: 'ok', target_url: null })),
    );

    const result = await reconcile(makeFakeApi(state), { ...baseConfig, holdLastGreen: true });
    assert.equal(result.checkpointState, 'passed');
    assert.equal(result.promoted, false);
    assert.equal(state.refs.get(LAST_GREEN_BRANCH), sha(2));
    assert.equal(state.lastGreenUpdates.length, 0);
  });

  it('does NOT freeze last-green when an unrelated workflow file changes', async () => {
    const state = emptyState(4);
    state.refs.set(LAST_GREEN_BRANCH, sha(3));
    state.refs.set(CHECKPOINT_BRANCH, sha(3));
    state.statuses.set(
      sha(3),
      LANES.map((l) => ({ context: l.context, state: 'success' as const, description: 'ok', target_url: null })),
    );
    // An unrelated iOS workflow changed: static runs, web/rust/e2e carry forward,
    // and once static passes, last-green advances automatically with zero manual tree pins.
    state.filesByCommit.set(sha(4), ['.github/workflows/ios_preview.yml']);

    const tick1 = await reconcile(makeFakeApi(state), baseConfig);
    assert.equal(tick1.checkpointSha, sha(4));
    assert.deepEqual(
      state.dispatches.map((d) => d.workflow),
      ['train_static.yml'],
    );

    state.statuses.get(sha(4))?.unshift({
      context: 'train/static',
      state: 'success',
      description: 'ok',
      target_url: null,
    });
    const tick2 = await reconcile(makeFakeApi(state), baseConfig);
    assert.equal(tick2.promoted, true);
    assert.equal(tick2.lastGreenAfter, sha(4));
  });
});

describe('failure reporting, timeout detection, and suspect ranking', () => {
  it('parses JUnit XML failures with filenames and message excerpts', () => {
    const xml = `
      <testsuites>
        <testsuite name="web">
          <testcase classname="src/features/crm/List.test.tsx" name="renders empty state" time="0.1" />
          <testcase classname="src/features/crm/List.test.tsx" name="filters companies" time="0.2">
            <failure message="Expected 3 rows, got 2">AssertionError: expected 3 to equal 2</failure>
          </testcase>
        </testsuite>
      </testsuites>`;
    const parsed = parseJunitXml(xml);
    assert.equal(parsed.length, 1);
    assert.equal(parsed[0].name, 'src/features/crm/List.test.tsx filters companies');
    assert.equal(parsed[0].file, 'src/features/crm/List.test.tsx');
    assert.equal(parsed[0].excerpt, 'Expected 3 rows, got 2');
  });

  it('captures timed-out jobs (cancelled conclusion) as failed jobs', () => {
    const jobs = extractFailedJobs(
      [
        {
          id: 1,
          name: 'Cloud Storage / test (1/3)',
          status: 'completed',
          conclusion: 'cancelled',
          steps: [{ name: 'run tests', conclusion: 'cancelled' }],
        },
        {
          id: 2,
          name: 'Report lane verdict',
          status: 'completed',
          conclusion: 'failure',
        },
      ],
      'Report lane verdict',
    );
    assert.deepEqual(jobs, [{ name: 'Cloud Storage / test (1/3)', step: 'run tests', conclusion: 'cancelled' }]);
  });

  it('ranks commits touching the failing feature above unrelated commits and drops docs commits', () => {
    const commits = [
      { sha: sha(10), title: 'docs: update readme', author: 'alice', pr: 100, files: ['README.md'] },
      { sha: sha(11), title: 'feat(web): tweak header', author: 'bob', pr: 101, files: ['apps/web/src/components/Header.tsx'] },
      { sha: sha(12), title: 'fix(crm): filter companies', author: 'carol', pr: 102, files: ['apps/web/src/features/crm/List.tsx'] },
    ];
    const suspects = rankSuspects(
      commits,
      laneByName('web'),
      [{ name: 'src/features/crm/List.test.tsx filters companies', file: 'src/features/crm/List.test.tsx', excerpt: 'boom' }],
      [{ name: 'Web App / Test (1/3)', step: 'Test', conclusion: 'failure' }],
    );

    assert.equal(suspects.length, 2);
    assert.equal(suspects[0].sha, sha(12));
    assert.equal(suspects[0].author, 'carol');
    assert.ok(suspects[0].score > suspects[1].score);
    assert.equal(suspects.some((s) => s.sha === sha(10)), false);
  });

  it('builds stable signatures and clear alert + culprit markdown', () => {
    const sig = failureSignature('rust', [{ name: 'test (2/3)', step: 'run tests', conclusion: 'cancelled' }], []);
    assert.equal(sig, 'rust:jobs:test (2/3):run tests:cancelled');

    const md = formatAlertMarkdown({
      schema: 'macro.ci.lane_failed.v1',
      event_id: 'web-1-1',
      timestamp: '2026-12-14T20:00:00Z',
      repository: 'macro-inc/macro-internal',
      lane: 'web',
      mode: 'checkpoint',
      failing_sha: sha(12),
      last_pass_sha: sha(9),
      last_green_sha: sha(9),
      run_id: 1,
      run_attempt: 1,
      run_url: 'https://github.com/macro-inc/macro-internal/actions/runs/1',
      signature: 'web:tests:foo',
      failed_jobs: [{ name: 'Web App / Test (1/3)', step: 'Test', conclusion: 'failure' }],
      failed_tests: [{ name: 'crm/List.test.tsx filters companies', file: 'crm/List.test.tsx', excerpt: 'boom' }],
      suspect_range: {
        commit_count: 3,
        compare_url: `https://github.com/macro-inc/macro-internal/compare/${sha(9)}...${sha(12)}`,
        top_suspects: [{ sha: sha(12), title: 'fix(crm): filter companies', author: 'carol', pr: 102, score: 12, matchedPaths: [] }],
        commits: [],
      },
      bisect_command: 'gh workflow run train_bisect.yml -f lane=web',
    });
    assert.match(md, /Main train `web` failed/);
    assert.match(md, /#102/);
    assert.match(md, /train_bisect\.yml/);

    const culpritMd = formatCulpritMarkdown({
      schema: 'macro.ci.culprit_identified.v1',
      event_id: 'bisect-web-42',
      timestamp: '2026-12-14T20:05:00Z',
      repository: 'macro-inc/macro-internal',
      lane: 'web',
      good_sha: sha(9),
      bad_sha: sha(12),
      culprit_sha: sha(12),
      culprit_parent_sha: sha(11),
      culprit_title: 'fix(crm): filter companies',
      culprit_author: 'carol',
      culprit_pr: 102,
      test_filter: 'src/features/crm/List.test.tsx',
      compare_url: `https://github.com/macro-inc/macro-internal/compare/${sha(11)}...${sha(12)}`,
      run_url: 'https://github.com/macro-inc/macro-internal/actions/runs/42',
    });
    assert.match(culpritMd, /Culprit identified/);
    assert.match(culpritMd, /carol/);
  });

  it('matches nested and root path globs accurately', () => {
    assert.equal(globMatchesPath('apps/web/**', 'apps/web/src/a/b.ts'), true);
    assert.equal(globMatchesPath('apps/web/**', 'crates/foo/src/lib.rs'), false);
    assert.equal(globMatchesPath('Cargo.toml', 'Cargo.toml'), true);
    assert.equal(globMatchesPath('Cargo.toml', 'crates/a/Cargo.toml'), false);
  });
});

describe('ASCII train-track status renderer', () => {
  it('renders 3-station track with feedback lookahead, carry-forward, running, and failed lanes', () => {
    const out = renderTrainStatus({
      repository: 'macro-inc/macro-internal',
      mode: 'active',
      hold: false,
      main: sha(30),
      checkpoint: sha(20),
      lastGreen: sha(10),
      commitsBehindMain: 5,
      checkpointAheadOfLastGreen: 2,
      mainAheadOfCheckpoint: 3,
      lanes: [
        {
          lane: 'static',
          context: 'train/static',
          checkpointStatus: 'success',
          description: 'Passed (checkpoint)',
          mainStatus: 'success',
          mainDescription: 'Passed (feedback)',
          latestRun: { id: 101, status: 'completed', conclusion: 'success', sha: sha(30), url: 'https://example.test/101' },
        },
        {
          lane: 'web',
          context: 'train/web',
          checkpointStatus: 'success',
          description: `Carry-forward from ${sha(10).slice(0, 7)}: no web inputs changed`,
          mainStatus: null,
          mainDescription: '',
          latestRun: null,
        },
        {
          lane: 'rust',
          context: 'train/rust',
          checkpointStatus: 'pending',
          description: '',
          mainStatus: null,
          mainDescription: '',
          latestRun: { id: 102, status: 'in_progress', conclusion: null, sha: sha(20), url: 'https://example.test/102' },
        },
        {
          lane: 'e2e',
          context: 'train/e2e',
          checkpointStatus: 'failure',
          description: 'Failed (1 test(s))',
          mainStatus: null,
          mainDescription: '',
          latestRun: { id: 103, status: 'completed', conclusion: 'failure', sha: sha(20), url: 'https://example.test/103' },
        },
      ],
    });
    assert.match(out, /mode: active/);
    assert.match(out, /static .*●═+●═+●.*PASS .*feedback/);
    assert.match(out, /web .*●┄+●.*CARRY .*0 runners/);
    assert.match(out, /rust .*═+>.*RUN .*#102/);
    assert.match(out, /e2e .*═+X.*FAIL/);
    assert.match(out, /Next:   just train-triage e2e/);
  });

  it('renders compact caught-up track when last-green equals main', () => {
    const out = renderTrainStatus({
      repository: 'macro-inc/macro-internal',
      mode: 'shadow',
      hold: false,
      main: sha(30),
      checkpoint: sha(30),
      lastGreen: sha(30),
      commitsBehindMain: 0,
      checkpointAheadOfLastGreen: 0,
      mainAheadOfCheckpoint: 0,
      lanes: LANES.map((lane) => ({
        lane: lane.name,
        context: lane.context,
        checkpointStatus: 'success' as const,
        description: lane.name === 'web' ? 'Carry-forward from 0000001' : 'Passed (checkpoint)',
        mainStatus: null,
        mainDescription: '',
        latestRun: null,
      })),
    });
    assert.match(out, /last-green = train\/checkpoint = main/);
    assert.match(out, /CARRY/);
    assert.match(out, /PASS/);
  });

  it('keeps showing FAST feedback when main advances past the in-flight feedback SHA', () => {
    const out = renderTrainStatus({
      repository: 'macro-inc/macro-internal',
      mode: 'shadow',
      hold: false,
      main: sha(32),
      checkpoint: sha(20),
      lastGreen: null,
      commitsBehindMain: null,
      checkpointAheadOfLastGreen: null,
      mainAheadOfCheckpoint: 4,
      lanes: [
        {
          lane: 'web',
          context: 'train/web',
          checkpointStatus: 'success',
          description: 'Passed (checkpoint)',
          mainStatus: null,
          mainDescription: '',
          latestRun: { id: 777, status: 'in_progress', conclusion: null, sha: sha(30), url: 'https://example.test/777' },
        },
      ],
    });
    assert.match(out, new RegExp(`web .*●═+>[ ]*│.*FAST  @ ${sha(30).slice(0, 7)} \\(#777\\)`));
  });

  it('does not show a manual feature-branch run as FAST main feedback', () => {
    const out = renderTrainStatus({
      repository: 'macro-inc/macro-internal',
      mode: 'shadow',
      hold: false,
      main: sha(32),
      checkpoint: sha(20),
      lastGreen: null,
      commitsBehindMain: null,
      checkpointAheadOfLastGreen: null,
      mainAheadOfCheckpoint: 4,
      lanes: [
        {
          lane: 'static',
          context: 'train/static',
          checkpointStatus: 'failure',
          description: 'Lane run #1 ended startup_failure',
          mainStatus: null,
          mainDescription: '',
          latestRun: {
            id: 888,
            status: 'in_progress',
            conclusion: null,
            sha: sha(99),
            branch: 'dev/fix-static',
            url: 'https://example.test/888',
          },
        },
      ],
    });
    assert.doesNotMatch(out, /FAST/);
    assert.match(out, /static .*FAIL/);
  });
});

describe('bisect reporter', () => {
  it('broadcasts macro.ci.culprit_identified.v1 cleanly without ReferenceError', async () => {
    const posted: { url: string; body: unknown }[] = [];
    const origFetch = globalThis.fetch;
    const origEnv = { ...process.env };
    globalThis.fetch = (async (input: string | URL | Request, init?: RequestInit) => {
      const url = String(input);
      if (init?.method === 'POST') {
        posted.push({ url, body: JSON.parse(String(init.body)) });
        return new Response(null, { status: 204 });
      }
      return new Response(
        JSON.stringify({
          commit: { message: 'feat(web): break button (#42)\n\nbody', author: { name: 'Dev' } },
          author: { login: 'dev-user' },
        }),
        { status: 200, headers: { 'content-type': 'application/json' } },
      );
    }) as typeof fetch;

    Object.assign(process.env, {
      GITHUB_REPOSITORY: 'macro-inc/macro-internal',
      GH_TOKEN: 'test-token',
      TRAIN_LANE: 'web',
      BISECT_GOOD_SHA: sha(1),
      BISECT_BAD_SHA: sha(5),
      BISECT_CULPRIT_SHA: sha(3),
      BISECT_PARENT_SHA: sha(2),
      BISECT_TEST_FILTER: 'src/Button.test.tsx',
      GITHUB_RUN_ID: '999',
      GITHUB_STEP_SUMMARY: '',
      POST_MERGE_EVENT_WEBHOOK_URL: '',
      MACRO_BUILD_ALERT_WEBHOOK_URL: '',
    });

    try {
      await reportBisectResult();
    } finally {
      globalThis.fetch = origFetch;
      for (const key of Object.keys(process.env)) {
        if (!(key in origEnv)) {
          delete process.env[key];
        }
      }
      Object.assign(process.env, origEnv);
    }

    assert.equal(posted.length, 1);
    assert.match(posted[0].url, /\/repos\/macro-inc\/macro-internal\/dispatches$/);
    const payload = posted[0].body as { event_type: string; client_payload: { schema: string; culprit_pr: number } };
    assert.equal(payload.event_type, 'ci-culprit-identified');
    assert.equal(payload.client_payload.schema, 'macro.ci.culprit_identified.v1');
    assert.equal(payload.client_payload.culprit_pr, 42);
  });
});
