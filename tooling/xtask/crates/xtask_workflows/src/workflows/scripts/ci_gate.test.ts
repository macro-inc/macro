// Verdicts of the CI gate. Run by xtask_workflows' tests.

import assert from 'node:assert/strict';
import { describe, test } from 'node:test';
import {
  ciSourceChanges,
  CONFLICTS,
  labelBlocker,
  STALE_MERGE,
  FORK_CHANGES_CI,
  forkOutcome,
  forkRunDistrust,
  GATE_JOB,
  gateOutcome,
  isOpenRequest,
  KEPT_PASS,
  PR_CI_PATH,
  remindOutcome,
  repeatOfPass,
  START_JOB,
} from './ci_gate.ts';

const HEAD = '0123456789abcdef0123456789abcdef01234567';

describe('gateOutcome', () => {
  test('passes when every called workflow passed or was path-skipped', () => {
    const outcome = gateOutcome(
      {
        start: { result: 'success' },
        'web-app': { result: 'success' },
        'cargo-deny': { result: 'skipped' },
      },
      HEAD,
    );

    assert.deepEqual(outcome, { state: 'success', description: 'Passed on 0123456' });
  });

  test('fails naming every workflow that did not pass', () => {
    const outcome = gateOutcome(
      {
        start: { result: 'success' },
        'web-app': { result: 'failure' },
        'cloud-storage': { result: 'cancelled' },
        infra: { result: 'success' },
      },
      HEAD,
    );

    assert.deepEqual(outcome, { state: 'failure', description: 'Failed: web-app, cloud-storage' });
  });

  test('leaves the status alone when start failed, because start already explained why', () => {
    const outcome = gateOutcome(
      { start: { result: 'failure' }, 'web-app': { result: 'skipped' } },
      HEAD,
    );

    assert.equal(outcome, null);
  });

  test('a skipped start never passes', () => {
    const outcome = gateOutcome(
      { start: { result: 'skipped' }, 'web-app': { result: 'skipped' } },
      HEAD,
    );

    assert.equal(outcome, null);
  });
});

describe('forkOutcome', () => {
  test('an unrelated label run reports nothing', () => {
    const outcome = forkOutcome(
      [
        { name: START_JOB, conclusion: 'skipped' },
        { name: GATE_JOB, conclusion: 'skipped' },
      ],
      HEAD,
      'run-ci',
    );

    assert.equal(outcome, null);
  });

  test('a cancelled run reports nothing', () => {
    const outcome = forkOutcome(
      [
        { name: START_JOB, conclusion: 'success' },
        { name: GATE_JOB, conclusion: 'cancelled' },
      ],
      HEAD,
      'run-ci',
    );

    assert.equal(outcome, null);
  });

  test('copies the gate job verdict', () => {
    const passed = forkOutcome(
      [
        { name: START_JOB, conclusion: 'success' },
        { name: 'Web App / Typecheck', conclusion: 'success' },
        { name: GATE_JOB, conclusion: 'success' },
      ],
      HEAD,
      'run-ci',
    );
    const failed = forkOutcome(
      [
        { name: START_JOB, conclusion: 'success' },
        { name: GATE_JOB, conclusion: 'failure' },
      ],
      HEAD,
      'run-ci',
    );

    assert.equal(passed?.state, 'success');
    assert.equal(failed?.state, 'failure');
  });

  test('a failed start fails with the command to run again', () => {
    const outcome = forkOutcome(
      [
        { name: START_JOB, conclusion: 'failure' },
        { name: GATE_JOB, conclusion: 'failure' },
      ],
      HEAD,
      'run-ci',
    );

    assert.deepEqual(outcome, {
      state: 'failure',
      description: 'Could not start on 0123456. Add the run-ci label again.',
    });
  });
});

describe('isOpenRequest', () => {
  test('only a pending request that no result has closed', () => {
    assert.equal(isOpenRequest({ state: 'pending', description: 'Running on 0123456' }), true);
    assert.equal(isOpenRequest({ state: 'success', description: 'Passed on 0123456' }), false);
    assert.equal(
      isOpenRequest({ state: 'pending', description: 'Not run on this commit. Run: ...' }),
      false,
    );
    assert.equal(isOpenRequest(undefined), false);
  });
});

describe('ciSourceChanges', () => {
  const base = {
    '.github': 'aaa',
    'tooling/xtask/crates/xtask_workflows': 'bbb',
    'tooling/xtask/crates/gh_workflow': 'ccc',
  };

  test('a fork that left the CI sources alone changes nothing', () => {
    assert.deepEqual(ciSourceChanges({ ...base }, base), []);
  });

  test('names each source whose tree differs', () => {
    assert.deepEqual(ciSourceChanges({ ...base, '.github': 'eee' }, base), ['.github']);
    assert.deepEqual(
      ciSourceChanges(
        { ...base, '.github': 'eee', 'tooling/xtask/crates/gh_workflow': 'fff' },
        base,
      ),
      ['.github', 'tooling/xtask/crates/gh_workflow'],
    );
  });

  test('a source missing on either side counts as changed', () => {
    // A fork that branched before a source existed fails closed until it
    // merges main.
    const { 'tooling/xtask/crates/gh_workflow': _, ...beforeVendoring } = base;
    assert.deepEqual(ciSourceChanges(beforeVendoring, base), [
      'tooling/xtask/crates/gh_workflow',
    ]);
    assert.deepEqual(ciSourceChanges({ ...base, '.github': null }, base), ['.github']);
    assert.deepEqual(
      ciSourceChanges(base, { ...base, 'tooling/xtask/crates/xtask_workflows': null }),
      ['tooling/xtask/crates/xtask_workflows'],
    );
  });
});

describe('forkRunDistrust', () => {
  test('trusts a pr-ci.yml run of a fork that left the CI sources alone', () => {
    assert.equal(forkRunDistrust(PR_CI_PATH, []), null);
  });

  test('a fork that changed the CI sources fails, whatever its jobs say', () => {
    assert.equal(forkRunDistrust(PR_CI_PATH, ['.github']), FORK_CHANGES_CI);
    assert.equal(forkRunDistrust('.github/workflows/other.yml', ['.github']), FORK_CHANGES_CI);
  });

  test('another workflow named PR CI is not trusted', () => {
    assert.equal(
      forkRunDistrust('.github/workflows/other.yml', []),
      `The run came from .github/workflows/other.yml, not ${PR_CI_PATH}`,
    );
  });
});

describe('labelBlocker', () => {
  test('a mergeable PR whose merge commit holds PR CI can start it', () => {
    assert.equal(labelBlocker(true, true), null);
    assert.equal(labelBlocker(null, true), null);
  });

  test('a conflicting PR runs no pull_request workflow', () => {
    assert.equal(labelBlocker(false, false), CONFLICTS);
  });

  test('a merge commit from before PR CI, or none, starts nothing', () => {
    assert.equal(labelBlocker(true, false), STALE_MERGE);
    assert.equal(labelBlocker(null, false), STALE_MERGE);
  });

  test('both explanations fit a commit status', () => {
    assert.ok(STALE_MERGE.length <= 140);
    assert.ok(CONFLICTS.length <= 140);
  });
});

describe('repeatOfPass', () => {
  const passed = { state: 'success', description: 'Passed on 0123456' };

  test('a request on a head that already passed runs nothing', () => {
    assert.equal(repeatOfPass(passed, HEAD, 'wolf/feature', '1'), true);
  });

  test('a head without a pass runs', () => {
    assert.equal(repeatOfPass(undefined, HEAD, 'wolf/feature', '1'), false);
    assert.equal(
      repeatOfPass({ state: 'failure', description: 'Failed: web-app' }, HEAD, 'wolf/feature', '1'),
      false,
    );
    assert.equal(
      repeatOfPass({ state: 'pending', description: 'Running on 0123456' }, HEAD, 'wolf/feature', '1'),
      false,
    );
  });

  test('a pass of another commit does not count', () => {
    assert.equal(
      repeatOfPass({ state: 'success', description: 'Passed on fedcba9' }, HEAD, 'wolf/feature', '1'),
      false,
    );
  });

  test('a merge train branch always runs', () => {
    assert.equal(repeatOfPass(passed, HEAD, 'train/42', '1'), false);
  });

  test('a re-run of the run always runs', () => {
    assert.equal(repeatOfPass(passed, HEAD, 'wolf/feature', '2'), false);
  });

  test('the request after a kept pass runs, so adding the label twice forces a run', () => {
    const kept = { state: 'success', description: `Passed on 0123456; ${KEPT_PASS}` };
    assert.equal(repeatOfPass(kept, HEAD, 'wolf/feature', '1'), false);
  });
});

describe('remindOutcome', () => {
  test('stays pending when post-merge train is unset, off, or shadow', () => {
    for (const mode of [undefined, '', 'off', 'shadow']) {
      const outcome = remindOutcome(mode, 'macro-inc/macro-internal', '42', 'run-ci');
      assert.equal(outcome.state, 'pending');
      assert.ok(outcome.description.includes('Not run on this commit'));
    }
  });

  test('auto-clears same-repo PRs in active post-merge train mode while keeping run-ci optional', () => {
    const outcome = remindOutcome('active', 'macro-inc/macro-internal', '42', 'run-ci');
    assert.equal(outcome.state, 'success');
    assert.ok(outcome.description.includes('post-merge'));
    // Must not match repeatOfPass so adding run-ci explicitly still runs PR CI.
    assert.equal(repeatOfPass(outcome, HEAD, 'wolf/feature', '1'), false);
  });
});
