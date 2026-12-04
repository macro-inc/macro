import { ChangesProvider, useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { checkDurationText } from '@entity/composed/list-entity/foreign';
import type {
  CodeReviewStack,
  GithubPullRequestCheckRun,
} from '@service-storage/generated/schemas';
import { fireEvent, within } from '@solidjs/testing-library';
import { createComponent, createRoot, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { PrPageProvider } from '../context/pr-page-context';
import { PrChecksDialog } from '../pr-checks-dialog';
import { createPrChecksView } from '../primitives/create-pr-checks-view';
import { createPrPageActions } from '../primitives/create-pr-page-actions';
import { createPrStackNavigation } from '../primitives/create-pr-stack-navigation';
import { prMergeState } from '../primitives/pr-merge-state';
import {
  parsePrSuggestion,
  prAdjacentFile,
  prAdjacentUnviewedFile,
  prCommentHasInlineAnchor,
  prFileCommentCounts,
  prPageReadyToMerge,
  prReviewIslandVisible,
  prRowHeight,
  prSamplesEnabled,
  prStatusBand,
  prVisibleChecks,
} from '../primitives/pr-page-state';
import { orderPrReviewers } from '../primitives/pr-reviewer-state';
import { adaptPrPage } from '../queries/pr-page-source';
import { PrReviewIsland } from '../views/pr-review-island';
import { PrPhoneReviewIslandContent } from '../views/shared/pr-file-navigation';
import { PrChecksStatusIcon } from '../views/shared/pr-header';
import { PrMergeBox } from '../views/shared/pr-merge-box';
import {
  groupChecks,
  groupChecksByJob,
  orderChecks,
  summarizeChecks,
} from './checks';
import { createSamplePrPage, samplePrPage } from './pr-page-samples';

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => vi.unstubAllGlobals());

const device = vi.hoisted(() => ({ touch: false }));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => device.touch,
}));
const check = (
  name: string,
  status: string,
  conclusion?: string
): GithubPullRequestCheckRun => ({
  id: name.length,
  name,
  status,
  conclusion,
});

const CHECKS = [
  check('typecheck', 'completed', 'success'),
  check('preview', 'completed', 'skipped'),
  check('unit tests', 'completed', 'failure'),
  check('queued', 'queued'),
  check('lint', 'completed', 'success'),
  check('deploy', 'completed', 'timed_out'),
  check('browser tests', 'in_progress'),
];

describe('check durations', () => {
  it('uses days and hours after a day, retaining hours and minutes below a day', () => {
    const run = {
      ...check('build', 'completed', 'success'),
      startedAt: '2026-01-01T00:00:00Z',
      completedAt: '2026-01-12T15:27:00Z',
    };
    expect(checkDurationText(run, 0)).toBe('11d 15h');
    expect(
      checkDurationText({ ...run, completedAt: '2026-01-01T23:27:00Z' }, 0)
    ).toBe('23h 27m');
  });

  it('does not age queued runs or finished conclusions as active runs', () => {
    const now = Date.parse('2026-01-12T15:27:00Z');
    const startedAt = '2026-01-01T00:00:00Z';
    expect(
      checkDurationText({ ...check('build', 'queued'), startedAt }, now)
    ).toBeUndefined();
    expect(
      checkDurationText(
        { ...check('build', 'in_progress', 'stale'), startedAt },
        now
      )
    ).toBeUndefined();
    expect(
      checkDurationText(
        { ...check('build', 'in_progress', 'cancelled'), startedAt },
        now
      )
    ).toBeUndefined();
  });
});

describe('summarizeChecks', () => {
  it('counts failures and pending checks, not only passes', () => {
    expect(summarizeChecks(CHECKS)).toEqual({
      failed: 2,
      pending: 2,
      passed: 2,
    });
  });

  it.each([
    'failure',
    'timed_out',
    'cancelled',
    'action_required',
    'startup_failure',
  ])(
    'counts a %s conclusion as failed, as the Reviews board does',
    (conclusion) => {
      expect(
        summarizeChecks([check('build', 'completed', conclusion)])
      ).toEqual({
        failed: 1,
        pending: 0,
        passed: 0,
      });
    }
  );

  it('honors terminal provider conclusions even when the stored status is unfinished', () => {
    expect(
      summarizeChecks([
        check('stale', 'in_progress', 'stale'),
        check('cancelled', 'queued', 'cancelled'),
        check('done', 'in_progress', 'success'),
      ])
    ).toEqual({ failed: 1, pending: 0, passed: 1 });
  });

  it('counts nothing for no checks', () => {
    expect(summarizeChecks([])).toEqual({ failed: 0, pending: 0, passed: 0 });
  });
});

describe('job grouping', () => {
  it('splits only the first separator, preserves wire names, and keeps one ungrouped tail', () => {
    const checks = [
      { id: 1, name: 'CI gate', status: 'completed', conclusion: 'success' },
      {
        id: 2,
        name: 'Web / Test / shard 1',
        status: 'completed',
        conclusion: 'failure',
        url: 'https://github.com/example/repo/actions/runs/2',
      },
      { id: 3, name: 'Cloud / Build', status: 'queued' },
      { id: 4, name: 'Web / Lint', status: 'in_progress' },
      { id: 5, name: 'CodeRabbit', status: 'completed', conclusion: 'success' },
      { id: 6, name: 'Web / ', status: 'completed', conclusion: 'skipped' },
    ];
    const grouped = groupChecksByJob(checks);
    expect(grouped.map((job) => job.name)).toEqual(['Web', 'Cloud', '']);
    expect(grouped[0].checks.map((entry) => entry.displayName)).toEqual([
      'Test / shard 1',
      'Lint',
      '',
    ]);
    expect(grouped[0].checks[0].check).toBe(checks[1]);
    expect(grouped[2].checks.map((entry) => entry.displayName)).toEqual([
      'CI gate',
      'CodeRabbit',
    ]);
    expect(checks[1].name).toBe('Web / Test / shard 1');
  });

  it('prioritizes jobs and runs by failures and unfinished work, preserving provider order within each priority', () => {
    const checks = [
      check('Standalone failure', 'completed', 'failure'),
      check('Passed / Build', 'completed', 'success'),
      check('Running first / Build', 'completed', 'success'),
      check('Failed first / Build', 'completed', 'success'),
      check('Skipped / Optional', 'completed', 'skipped'),
      check('Failed second / Test', 'completed', 'failure'),
      check('Failed second / Build', 'queued'),
      check('Failed first / Optional', 'completed', 'skipped'),
      check('Running second / Build', 'queued'),
      check('Mixed / Optional', 'completed', 'skipped'),
      check('Failed first / Test', 'completed', 'failure'),
      check('Failed first / Deploy', 'in_progress'),
      check('Running first / Test', 'in_progress'),
      check('Mixed / Test', 'completed', 'success'),
      check('Standalone neutral', 'completed', 'neutral'),
      check('Standalone queued', 'queued'),
    ];
    const grouped = groupChecksByJob(checks);
    expect(grouped.map((job) => [job.name, job.outcome])).toEqual([
      ['Failed first', 'failed'],
      ['Failed second', 'failed'],
      ['Running first', 'pending'],
      ['Running second', 'pending'],
      ['Passed', 'passed'],
      ['Skipped', 'other'],
      ['Mixed', 'passed'],
      ['', 'failed'],
    ]);
    expect(grouped[0].checks.map((entry) => entry.displayName)).toEqual([
      'Test',
      'Deploy',
      'Build',
      'Optional',
    ]);
    expect(grouped[7].checks.map((entry) => entry.displayName)).toEqual([
      'Standalone failure',
      'Standalone queued',
      'Standalone neutral',
    ]);
    expect(checks[0].name).toBe('Standalone failure');
    expect(checks[3].name).toBe('Failed first / Build');
  });

  it('keeps spanning jobs together and applies each filter before job grouping', () => {
    createRoot((dispose) => {
      const view = createPrChecksView(() => [
        check('Web / build', 'completed', 'failure'),
        check('Web / test', 'in_progress'),
        check('Web / lint', 'completed', 'success'),
        check('Web / optional', 'completed', 'skipped'),
      ]);
      expect(view.jobs.map((job) => job.checks.length)).toEqual([4]);
      view.onFilterChange('failed');
      expect(
        view.jobs.map((job) => job.checks.map((entry) => entry.displayName))
      ).toEqual([['build']]);
      view.onFilterChange('pending');
      expect(
        view.jobs.map((job) => job.checks.map((entry) => entry.displayName))
      ).toEqual([['test']]);
      view.onFilterChange('passed');
      expect(
        view.jobs.map((job) => job.checks.map((entry) => entry.displayName))
      ).toEqual([['lint']]);
      view.onFilterChange('all');
      expect(view.jobs.map((job) => job.checks.length)).toEqual([4]);
      dispose();
    });
  });

  it('expands new jobs by default and preserves explicit job toggles across filters and check updates', () => {
    createRoot((dispose) => {
      const [checks, setChecks] = createSignal([
        check('Web / build', 'completed', 'failure'),
        check('Web / lint', 'completed', 'success'),
        check('__proto__ / test', 'queued'),
        check('CI gate', 'queued'),
      ]);
      const view = createPrChecksView(checks);
      expect(view.jobOpen('Web')).toBe(true);
      expect(view.jobOpen('__proto__')).toBe(true);
      expect(view.jobOpen('')).toBe(true);
      view.toggleJob('Web');
      view.toggleJob('');
      view.onFilterChange('passed');
      expect(view.jobOpen('Web')).toBe(false);
      expect(view.jobOpen('__proto__')).toBe(true);
      setChecks([...checks(), check('Cloud / build', 'queued')]);
      view.onFilterChange('all');
      expect(view.jobOpen('Cloud')).toBe(true);
      expect(view.jobOpen('Web')).toBe(false);
      expect(view.jobOpen('')).toBe(false);
      view.toggleJob('Web');
      expect(view.jobOpen('Web')).toBe(true);
      dispose();
    });
  });
});

describe('orderChecks', () => {
  it('lists failed checks first, then pending ones, keeping GitHub order within each', () => {
    expect(orderChecks(CHECKS).map((c) => c.name)).toEqual([
      'unit tests',
      'deploy',
      'queued',
      'browser tests',
      'typecheck',
      'preview',
      'lint',
    ]);
  });

  it('leaves the given list unchanged', () => {
    const names = CHECKS.map((c) => c.name);
    orderChecks(CHECKS);
    expect(CHECKS.map((c) => c.name)).toEqual(names);
  });
});

describe('stack navigation', () => {
  it('opens stored PR identities directly and resolves provider identities only on demand', async () => {
    const opened: string[] = [];
    const { navigation, dispose } = createRoot((dispose) => ({
      dispose,
      navigation: createPrStackNavigation({
        page: () => ({
          id: 'current-pr',
          prRef: { owner: 'example', repo: 'repo', number: 1 },
        }),
        account: () => 'account',
        resolve: async (ref) => (ref.number === 2 ? 'resolved-pr' : undefined),
        open: (id, newSplit) => opened.push(`${id}:${newSplit}`),
        unavailable: () => {
          throw new Error('Expected a resolved identity');
        },
      }),
    }));
    try {
      await navigation.open(
        { id: 'stored-pr', title: 'Stored', status: 'open' },
        true
      );
      await navigation.open({
        id: 'provider:2',
        title: 'Provider',
        status: 'open',
        url: 'https://github.com/example/repo/pull/2',
      });
      expect(opened).toEqual(['stored-pr:true', 'resolved-pr:false']);
    } finally {
      dispose();
    }
  });

  it.each(['active', 'account change', 'unmount'] as const)(
    'handles a failed provider lookup while %s',
    async (lifetime) => {
      let failures = 0;
      const rejectors: ((error: Error) => void)[] = [];
      const [account, setAccount] = createSignal('first-account');
      const { navigation, dispose } = createRoot((dispose) => ({
        dispose,
        navigation: createPrStackNavigation({
          page: () => ({
            id: 'current-pr',
            prRef: { owner: 'example', repo: 'repo', number: 1 },
          }),
          account,
          resolve: () => new Promise((_, reject) => rejectors.push(reject)),
          open: () => {
            throw new Error('Failed lookups cannot navigate');
          },
          unavailable: () => {
            failures += 1;
          },
        }),
      }));
      try {
        const pending = navigation.open({
          id: 'provider:2',
          title: 'Provider',
          status: 'open',
          number: 2,
        });
        if (lifetime === 'account change') setAccount('next-account');
        if (lifetime === 'unmount') dispose();
        const reject = rejectors[0];
        if (!reject) throw new Error('Expected an outstanding lookup');
        reject(new Error('Lookup failed'));
        await expect(pending).resolves.toBeUndefined();
        expect(failures).toBe(lifetime === 'active' ? 1 : 0);
        if (lifetime !== 'unmount')
          expect(navigation.opening()).toBeUndefined();
      } finally {
        dispose();
      }
    }
  );

  it.each(['newer selection', 'account change', 'unmount'] as const)(
    'does not open a late provider result after %s',
    async (change) => {
      const opened: string[] = [];
      const resolvers: ((id: string | undefined) => void)[] = [];
      const [account, setAccount] = createSignal('first-account');
      const { navigation, dispose } = createRoot((dispose) => ({
        dispose,
        navigation: createPrStackNavigation({
          page: () => ({
            id: 'current-pr',
            prRef: { owner: 'example', repo: 'repo', number: 1 },
          }),
          account,
          resolve: () => new Promise((resolve) => resolvers.push(resolve)),
          open: (id) => opened.push(id),
          unavailable: () => {
            throw new Error('Discarded results stay silent');
          },
        }),
      }));
      const pending = navigation.open({
        id: 'provider:2',
        title: 'Provider',
        status: 'open',
        number: 2,
      });
      if (change === 'newer selection')
        await navigation.open({ id: 'new-pr', title: 'New', status: 'open' });
      if (change === 'account change') setAccount('next-account');
      if (change === 'unmount') dispose();
      const resolve = resolvers[0];
      if (!resolve) throw new Error('Expected an outstanding lookup');
      resolve('late-pr');
      await pending;
      expect(opened).toEqual(change === 'newer selection' ? ['new-pr'] : []);
      dispose();
    }
  );
});

describe('PR page capabilities', () => {
  it('does not expose unbuilt writes or execute blocked and pending lifecycle actions', async () => {
    const run = vi.fn();
    let blocked = true;
    let pending = false;
    const actions = createPrPageActions({
      all: () => [
        {
          key: 'close',
          label: 'Close',
          icon: () => null,
          run,
          disabledReason: blocked ? 'blocked' : undefined,
        },
      ],
      pending: () => pending,
    });
    for (const action of [
      actions.comment,
      actions.reply,
      actions.addToReview,
      actions.submitReview,
      actions.markViewed,
      actions.resolveThread,
      actions.commitSuggestion,
      actions.mergeWhenReady,
      actions.rerunChecks,
      actions.linkTask,
    ]) {
      expect(action.available()).toBe(false);
      expect(action.run).toBeUndefined();
    }
    await actions.changeState.run?.('close');
    expect(run).not.toHaveBeenCalled();
    blocked = false;
    pending = true;
    await actions.changeState.run?.('close');
    expect(run).not.toHaveBeenCalled();
    pending = false;
    await actions.changeState.run?.('close');
    expect(run).toHaveBeenCalledOnce();
  });

  it('keeps outdated and side-less comments out of diff line annotations', () => {
    expect(
      prCommentHasInlineAnchor({
        id: 1,
        source: 'review_comment',
        body: '',
        path: 'a.ts',
        line: 12,
      })
    ).toBe(false);
    expect(
      prCommentHasInlineAnchor({
        id: 2,
        source: 'review_comment',
        body: '',
        path: 'a.ts',
        originalLine: 12,
        diffSide: 'additions',
      })
    ).toBe(false);
    expect(
      prCommentHasInlineAnchor({
        id: 3,
        source: 'issue_comment',
        body: '',
        path: 'a.ts',
        line: 12,
        diffSide: 'additions',
      })
    ).toBe(false);
    expect(
      prCommentHasInlineAnchor({
        id: 4,
        source: 'review_comment',
        body: '',
        path: 'a.ts',
        line: 12,
        diffSide: 'deletions',
      })
    ).toBe(true);
  });

  it('shows navigation only for populated Changes and stops at file boundaries', () => {
    expect(prReviewIslandVisible(false, 3)).toBe(false);
    expect(prReviewIslandVisible(true, 0)).toBe(false);
    expect(prReviewIslandVisible(true, 3)).toBe(true);
    expect(prAdjacentFile(['a', 'b', 'c'], undefined, 1)).toBe('a');
    expect(prAdjacentFile(['a', 'b', 'c'], undefined, -1)).toBeUndefined();
    expect(prAdjacentFile(['a', 'b', 'c'], 'a', -1)).toBeUndefined();
    expect(prAdjacentFile(['a', 'b', 'c'], 'a', 1)).toBe('b');
    expect(prAdjacentFile(['a', 'b', 'c'], 'b', -1)).toBe('a');
    expect(prAdjacentFile(['a', 'b', 'c'], 'c', 1)).toBeUndefined();
    expect(prAdjacentFile([], undefined, 1)).toBeUndefined();
  });
  it('skips viewed files and never wraps beyond either end', () => {
    expect(prAdjacentUnviewedFile(['a', 'b', 'c'], ['b'], 'a', 1)).toBe('c');
    expect(prAdjacentUnviewedFile(['a', 'b', 'c'], ['b'], 'c', -1)).toBe('a');
    expect(prAdjacentUnviewedFile(['a', 'b', 'c'], [], 'c', 1)).toBeUndefined();
    expect(
      prAdjacentUnviewedFile(['a', 'b', 'c'], [], 'a', -1)
    ).toBeUndefined();
    expect(prAdjacentUnviewedFile(['a'], [], undefined, 1)).toBe('a');
    expect(prAdjacentUnviewedFile(['a'], [], undefined, -1)).toBeUndefined();
    expect(prAdjacentUnviewedFile(['a'], ['a'], undefined, 1)).toBeUndefined();
  });
});

describe('PR page state', () => {
  it('keeps pending checks first and expands beyond the initial five checks', () => {
    expect(prVisibleChecks(CHECKS, false).map((check) => check.name)).toEqual([
      'queued',
      'browser tests',
      'unit tests',
      'deploy',
      'typecheck',
    ]);
    expect(prVisibleChecks(CHECKS, true).map((check) => check.name)).toEqual([
      'queued',
      'browser tests',
      'unit tests',
      'deploy',
      'typecheck',
      'preview',
      'lint',
    ]);
  });

  it('remembers an explicit development sample choice for the session and clears it on disable', () => {
    const values = new Map<string, string>();
    const storage = {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => {
        values.set(key, value);
      },
      removeItem: (key: string) => {
        values.delete(key);
      },
    };
    expect(
      prSamplesEnabled({
        devMode: true,
        localVite: false,
        search: '?pr-samples=1',
        storage,
      })
    ).toBe(true);
    expect(
      prSamplesEnabled({ devMode: true, localVite: false, search: '', storage })
    ).toBe(true);
    expect(
      prSamplesEnabled({
        devMode: true,
        localVite: false,
        search: '?pr-samples=0',
        storage,
      })
    ).toBe(false);
    expect(
      prSamplesEnabled({ devMode: true, localVite: false, search: '', storage })
    ).toBe(false);
  });

  it('keeps lifecycle above review and check tints', () => {
    const failing = [check('build', 'completed', 'failure')];
    const reviewers = [
      { githubUserId: '1', state: 'changes_requested' as const },
    ];
    expect(
      prStatusBand({
        status: 'merged',
        draft: true,
        checks: failing,
        reviewers,
      })
    ).toBe('merged');
    expect(
      prStatusBand({ status: 'open', draft: true, checks: failing, reviewers })
    ).toBe('draft');
    expect(prStatusBand({ status: 'open', checks: failing, reviewers })).toBe(
      'changes-requested'
    );
    expect(prStatusBand({ status: 'open', checks: failing })).toBe(
      'checks-failing'
    );
  });

  it('uses the failing-check band for conflicts even when checks pass or fail', () => {
    expect(prStatusBand({ status: 'open', mergeState: 'conflicting' })).toBe(
      'checks-failing'
    );
    expect(
      prStatusBand({
        status: 'open',
        mergeState: 'conflicting',
        checks: [check('build', 'completed', 'success')],
      })
    ).toBe('checks-failing');
    expect(
      prStatusBand({
        status: 'open',
        mergeState: 'conflicting',
        checks: [check('build', 'completed', 'failure')],
      })
    ).toBe('checks-failing');
    expect(prStatusBand({ status: 'open', mergeState: 'unknown' })).toBe(
      'open'
    );
  });

  it('blocks known conflicts and unfinished requirements without blocking unknown mergeability', () => {
    expect(prPageReadyToMerge({ status: 'open', draft: false })).toBe(true);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: false,
        mergeState: 'unknown',
      })
    ).toBe(true);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: false,
        requiredApprovals: 2,
        reviewers: [{ githubUserId: '1', state: 'approved' }],
      })
    ).toBe(false);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: false,
        mergeState: 'conflicting',
      })
    ).toBe(false);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: false,
        mergeState: 'mergeable',
        checks: [check('build', 'queued')],
      })
    ).toBe(false);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: false,
        mergeState: 'mergeable',
        reviewers: [{ githubUserId: '1', state: 'requested' }],
      })
    ).toBe(false);
    expect(
      prPageReadyToMerge({
        status: 'closed',
        draft: false,
        mergeState: 'mergeable',
      })
    ).toBe(false);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: true,
        mergeState: 'mergeable',
      })
    ).toBe(false);
    expect(
      prPageReadyToMerge({
        status: 'open',
        draft: false,
        mergeState: 'mergeable',
        checks: [check('build', 'completed', 'success')],
        reviewers: [{ githubUserId: '1', state: 'approved' }],
      })
    ).toBe(true);
  });

  it('counts only file review comments and parses a fenced suggestion', () => {
    expect(
      prFileCommentCounts([
        { id: 1, source: 'review_comment', path: 'src/a.ts', body: '' },
        { id: 2, source: 'review_comment', path: 'src/a.ts', body: '' },
        { id: 3, source: 'issue_comment', path: 'src/a.ts', body: '' },
      ])
    ).toEqual({ 'src/a.ts': 2 });
    expect(
      parsePrSuggestion('Before\n```suggestion\nnew value\n```\nAfter')
    ).toEqual({
      before: 'Before',
      suggestion: 'new value',
      after: 'After',
    });
  });

  it('counts filenames that overlap with object prototype properties', () => {
    const counts = prFileCommentCounts([
      { id: 1, source: 'review_comment', path: '__proto__', body: '' },
      { id: 2, source: 'review_comment', path: '__proto__', body: '' },
      { id: 3, source: 'review_comment', path: 'constructor', body: '' },
    ]);
    expect(Object.hasOwn(counts, '__proto__')).toBe(true);
    expect(Object.getOwnPropertyDescriptor(counts, '__proto__')?.value).toBe(2);
    expect(counts.constructor).toBe(1);
  });

  it('returns no count for absent inherited keys while counting literal names', () => {
    const counts = prFileCommentCounts([
      { id: 1, source: 'review_comment', path: 'constructor', body: '' },
      { id: 2, source: 'review_comment', path: 'toString', body: '' },
    ]);
    expect(counts.constructor).toBe(1);
    expect(counts.toString).toBe(1);
    expect(counts['hasOwnProperty']).toBeUndefined();
    expect(counts['valueOf']).toBeUndefined();
  });

  it('parses empty deletion suggestions with surrounding text', () => {
    expect(parsePrSuggestion('Before\n```suggestion\n\n```\nAfter')).toEqual({
      before: 'Before',
      suggestion: '',
      after: 'After',
    });
    expect(parsePrSuggestion('Before\n```suggestion\n```\nAfter')).toEqual({
      before: 'Before',
      suggestion: '',
      after: 'After',
    });
    expect(parsePrSuggestion('```suggestion\n```')).toEqual({
      before: '',
      suggestion: '',
      after: '',
    });
  });
  it('uses compact and touch row sizes and gates samples before browser reads', () => {
    expect(prRowHeight('compact')).toBe(30);
    expect(prRowHeight('touch')).toBe(44);
    const storage = {
      getItem: () => {
        throw Error('storage read');
      },
      setItem: () => {
        throw Error('storage write');
      },
      removeItem: () => {
        throw Error('storage remove');
      },
    };
    expect(
      prSamplesEnabled({
        devMode: false,
        localVite: false,
        search: '?pr-samples=1',
        storage,
      })
    ).toBe(false);
    expect(
      prSamplesEnabled({
        devMode: true,
        localVite: false,
        search: '?pr-samples=1',
      })
    ).toBe(true);
    expect(
      prSamplesEnabled({
        devMode: true,
        localVite: false,
        search: '?pr-samples=1',
        storage,
      })
    ).toBe(true);
    expect(
      prSamplesEnabled({ devMode: true, localVite: false, search: '', storage })
    ).toBe(false);
  });
});

describe('grouped checks', () => {
  it('keeps every run in its actual state without mutating the source', () => {
    const groups = groupChecks(CHECKS);
    expect(groups.failed.map((run) => run.name)).toEqual([
      'unit tests',
      'deploy',
    ]);
    expect(groups.pending.map((run) => run.name)).toEqual([
      'queued',
      'browser tests',
    ]);
    expect(groups.passed.map((run) => run.name)).toEqual(['typecheck', 'lint']);
    expect(groups.other.map((run) => run.name)).toEqual(['preview']);
    expect(Object.values(groups).flat()).toHaveLength(CHECKS.length);
    expect(CHECKS[0].name).toBe('typecheck');
    expect(prVisibleChecks(CHECKS, false, 3)).toHaveLength(3);
    expect(prVisibleChecks(CHECKS, true, 3)).toHaveLength(7);
  });
});

describe('C1 grouped checks', () => {
  it.each([false, true])(
    'filters job groups and keeps run metadata honest (touch: %s)',
    (touch) => {
      device.touch = touch;
      vi.stubGlobal(
        'ResizeObserver',
        class {
          observe() {}
          unobserve() {}
          disconnect() {}
        }
      );
      const container = document.createElement('div');
      document.body.append(container);
      const source = createSamplePrPage();
      const sample = source.page();
      if (!sample) throw new Error('Missing sample');
      const checks = [
        {
          id: 501,
          name: 'Failed run',
          status: 'completed',
          conclusion: 'failure',
          url: 'https://github.com/example-org/example-repo/actions/runs/501',
          startedAt: '2026-01-01T00:00:00Z',
          completedAt: '2026-01-01T00:01:00Z',
        },
        { id: 502, name: 'Queued run', status: 'queued' },
        {
          id: 503,
          name: 'Passed run',
          status: 'completed',
          conclusion: 'success',
        },
        {
          id: 504,
          name: 'Skipped run',
          status: 'completed',
          conclusion: 'skipped',
        },
      ];
      const dispose = render(
        () =>
          createComponent(PrChecksDialog, {
            page: { ...sample, pullRequest: { ...sample.pullRequest, checks } },
            open: true,
            onOpenChange: () => {},
          }),
        container
      );
      try {
        const dialog = document.querySelector('[role="dialog"]');
        if (!(dialog instanceof HTMLElement))
          throw new Error('Missing checks overlay');
        const frameClass = dialog.className;
        const header = dialog.firstElementChild;
        const list = dialog.querySelector('.overflow-y-auto');
        if (!touch) {
          expect(
            dialog.classList.contains('h-[min(45rem,calc(100dvh-10rem))]')
          ).toBe(true);
          expect(list?.classList.contains('flex')).toBe(true);
          expect(list?.classList.contains('flex-col')).toBe(true);
          expect(list?.classList.contains('overflow-y-auto')).toBe(true);
        }
        if (touch) {
          expect(dialog.style.getPropertyValue('--drawer-h')).toBe('100dvh');
          expect(dialog.style.getPropertyValue('--drawer-max-h')).toBe(
            '100dvh'
          );
          expect(
            dialog.querySelector('[data-drawer-scroll-body]')
          ).not.toBeNull();
        }
        if (!touch) {
          const runningTab = dialog.querySelector(
            'input[value="pending"]'
          )?.parentElement;
          if (!(runningTab instanceof HTMLElement))
            throw new Error('Missing running filter');
          expect(runningTab.querySelector('svg')).not.toBeNull();
          expect(
            runningTab.querySelector('.motion-safe\\:animate-spin')
          ).toBeNull();
        }
        const select = (value: string) => {
          const input = dialog.querySelector(`input[value="${value}"]`);
          if (!(input instanceof HTMLInputElement))
            throw new Error('Missing filter');
          input.click();
          expect(dialog.className).toBe(frameClass);
          expect(dialog.firstElementChild).toBe(header);
          expect(dialog.querySelector('.overflow-y-auto')).toBe(list);
        };
        expect(
          within(dialog)
            .getAllByRole('group')
            .map((group) => group.getAttribute('aria-label'))
            .filter((label) => label !== null)
        ).toEqual(['Other']);
        expect(within(dialog).queryByText('Passed run')).not.toBeNull();
        select('passed');
        expect(within(dialog).queryByText('Passed run')).not.toBeNull();
        expect(within(dialog).getAllByText('Passed run')).toHaveLength(1);
        expect(
          within(dialog).queryByRole('group', { name: 'Passed' })
        ).toBeNull();
        select('failed');
        expect(
          within(dialog).queryByRole('group', { name: 'Failing' })
        ).toBeNull();
        expect(
          within(dialog).queryByRole('group', { name: 'Passed' })
        ).toBeNull();
        expect(
          within(dialog)
            .getByRole('link', { name: /Failed run/ })
            .getAttribute('href')
        ).toBe(checks[0].url);
        const failedLink = within(dialog).getByRole<HTMLAnchorElement>('link', {
          name: /Failed run/,
        });
        expect(failedLink?.textContent).toContain('Failed run');
        expect(failedLink?.target).toBe('_blank');
        expect(failedLink?.querySelector('button')).toBeNull();
        expect(failedLink.parentElement?.textContent).toContain('1m 0s');
        select('pending');
        const queued = within(dialog).getByText('Queued run').parentElement;
        expect(queued?.querySelector('a')).toBeNull();
        expect(queued?.textContent).toBe('Queued run');
        select('passed');
        expect(within(dialog).queryByText('Passed run')).not.toBeNull();
        select('all');
        expect(within(dialog).queryByText('Passed run')).not.toBeNull();
        expect(within(dialog).queryByText('Skipped run')).not.toBeNull();
      } finally {
        dispose();
        container.remove();
        device.touch = false;
        vi.unstubAllGlobals();
      }
    }
  );

  it.each([false, true])(
    'shows empty state for every filter, including zero checks (touch: %s)',
    (touch) => {
      device.touch = touch;
      vi.stubGlobal(
        'ResizeObserver',
        class {
          observe() {}
          unobserve() {}
          disconnect() {}
        }
      );
      const container = document.createElement('div');
      document.body.append(container);
      const sample = samplePrPage();
      const [checks, setChecks] = createSignal([
        {
          id: 505,
          name: 'Passed run',
          status: 'completed',
          conclusion: 'success',
        },
      ]);
      const dispose = render(
        () =>
          createComponent(PrChecksDialog, {
            get page() {
              return {
                ...sample,
                pullRequest: { ...sample.pullRequest, checks: checks() },
              };
            },
            open: true,
            onOpenChange: () => {},
          }),
        container
      );
      try {
        const dialog = document.querySelector('[role="dialog"]');
        if (!(dialog instanceof HTMLElement))
          throw new Error('Missing checks overlay');
        expect(within(dialog).queryByText('Passed run')).not.toBeNull();
        for (const [filter, text] of [
          ['failed', 'No failed checks'],
          ['pending', 'No running checks'],
        ]) {
          const input = dialog.querySelector<HTMLInputElement>(
            `input[value="${filter}"]`
          );
          if (!input) throw new Error('Missing filter');
          input.click();
          expect(
            ['Failing', 'Running', 'Passed', 'Other'].every(
              (name) => within(dialog).queryByRole('group', { name }) === null
            )
          ).toBe(true);
          expect(dialog.textContent).toContain(text);
        }
        setChecks([]);
        for (const [filter, text] of [
          ['all', 'No checks'],
          ['failed', 'No failed checks'],
          ['pending', 'No running checks'],
          ['passed', 'No passed checks'],
        ]) {
          const input = dialog.querySelector<HTMLInputElement>(
            `input[value="${filter}"]`
          );
          if (!input) throw new Error('Missing filter');
          input.click();
          expect(document.querySelector('[role="dialog"]')).toBe(dialog);
          expect(
            ['Failing', 'Running', 'Passed', 'Other'].every(
              (name) => within(dialog).queryByRole('group', { name }) === null
            )
          ).toBe(true);
          expect(dialog.textContent).toContain(text);
        }
      } finally {
        dispose();
        container.remove();
        device.touch = false;
        vi.unstubAllGlobals();
      }
    }
  );
});

describe('M2 merge policy', () => {
  it('keeps headline priority aligned with every independent blocker', () => {
    const sample = samplePrPage('author-ready');
    const page = {
      ...sample,
      mergeState: 'conflicting' as const,
      reviewers: [{ githubUserId: '101', state: 'changes_requested' as const }],
      pullRequest: {
        ...sample.pullRequest,
        draft: true,
        checks: [
          {
            id: 601,
            name: 'Failure',
            status: 'completed',
            conclusion: 'failure',
          },
          { id: 602, name: 'Running', status: 'queued' },
        ],
      },
    };
    expect(prMergeState(page).blocker).toBe('draft');
    const opened = {
      ...page,
      pullRequest: { ...page.pullRequest, draft: false },
    };
    expect(prMergeState(opened).blocker).toBe('conflicts');
    const unknown = { ...opened, mergeState: 'unknown' as const };
    expect(prMergeState(unknown).blocker).toBe('checks-failed');
    const running = {
      ...unknown,
      pullRequest: {
        ...unknown.pullRequest,
        checks: unknown.pullRequest.checks.slice(1),
      },
    };
    expect(prMergeState(running).blocker).toBe('changes-requested');
    const waiting = {
      ...running,
      reviewers: [{ githubUserId: '101', state: 'requested' as const }],
    };
    expect(prMergeState(waiting).blocker).toBe('review-requested');
    const reviewed = { ...running, reviewers: sample.reviewers };
    expect(prMergeState(reviewed).blocker).toBe('checks-running');
    expect(
      prMergeState({
        ...reviewed,
        pullRequest: { ...reviewed.pullRequest, checks: [] },
      }).blocker
    ).toBe('ready');
  });

  it('does not impersonate a requested reviewer or invent review metadata', () => {
    expect(prMergeState(samplePrPage('reviewer-waiting')).viewerRequested).toBe(
      true
    );
    expect(prMergeState(samplePrPage('author-waiting')).viewerRequested).toBe(
      false
    );
    const page = samplePrPage('author-changes-requested');
    const state = prMergeState(page);
    expect(state.viewerRequestedChanges).toBe(false);
    expect(state.review?.id).toBe(10);
    expect(state.reviewComments).toBe(1);
    expect(
      prMergeState(samplePrPage('reviewer-changes-requested'))
        .viewerRequestedChanges
    ).toBe(true);
    expect(
      prMergeState({ ...page, comments: [] }).reviewComments
    ).toBeUndefined();
    expect(
      prMergeState({
        ...samplePrPage('reviewer-waiting'),
        viewerGithubUserId: undefined,
        viewerIsReviewer: undefined,
      }).viewerReviewer
    ).toBe(false);
  });

  it('uses linked identities only for the current viewer and keeps unknown identities absent', () => {
    const page = samplePrPage('author-waiting');
    const data = {
      id: page.id,
      prRef: page.prRef,
      pullRequest: page.pullRequest,
      authorGithubUserId: '100',
      requestedReviewers: page.requestedReviewers?.map((user) => ({
        ...user,
        login: user.login ?? undefined,
      })),
      linkedMacroUsers: { '100': 'example-author', '101': 'example-reviewer' },
    };
    const author = adaptPrPage(data, page.changes, undefined, 'example-author');
    expect(author.viewerIsAuthor).toBe(true);
    expect(author.viewerIsReviewer).toBe(false);
    const reviewer = adaptPrPage(
      data,
      page.changes,
      undefined,
      'example-reviewer'
    );
    expect(reviewer.viewerIsAuthor).toBe(false);
    expect(reviewer.viewerIsReviewer).toBe(true);
    const unknown = adaptPrPage(
      data,
      page.changes,
      undefined,
      'example-unlinked'
    );
    expect(unknown.viewerGithubUserId).toBeUndefined();
    expect(unknown.viewerIsAuthor).toBeUndefined();
    expect(unknown.requiredApprovals).toBeUndefined();
    expect(unknown.conflictingFiles).toBeUndefined();
  });
});

describe('merge-box conflict status', () => {
  it('shows known, missing-base, and unknown mergeability without changing blocker priority or checks', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const source = createSamplePrPage('author-ready');
    const sample = source.page();
    if (!sample) throw new Error('Missing sample');
    const [page, setPage] = createSignal(sample);
    const dispose = render(
      () =>
        createComponent(PrPageProvider, {
          value: source,
          get children() {
            return createComponent(ChangesProvider, {
              context: {
                source: source.changesSource,
                host: {
                  scopeKey: () => undefined,
                  pullRequestUrl: () => undefined,
                  openExternal: () => undefined,
                  copyText: async () => true,
                  notify: () => undefined,
                },
              },
              storage: {
                getItem: () => null,
                setItem: () => undefined,
                removeItem: () => undefined,
              },
              get children() {
                return createComponent(PrMergeBox, {
                  get page() {
                    return page();
                  },
                });
              },
            });
          },
        }),
      container
    );
    try {
      const conflictRow = (text: string) => {
        const label = within(container).getByText(text);
        const row = label.parentElement;
        if (!row) throw new Error('Missing conflict status row');
        expect(row.classList.contains('min-h-8')).toBe(true);
        expect(row.classList.contains('touch:min-h-11')).toBe(true);
        return row;
      };
      expect(
        conflictRow('No conflicts with main').querySelector('.text-success')
      ).not.toBeNull();
      expect(
        container.querySelector('[data-slot="card-header"]')?.textContent
      ).toContain('Ready to merge');
      expect(
        container.querySelector('button[aria-haspopup="dialog"]')
      ).not.toBeNull();
      setPage({ ...sample, baseBranch: undefined });
      expect(
        conflictRow('No conflicts').querySelector('.text-success')
      ).not.toBeNull();
      setPage({ ...sample, mergeState: 'unknown' });
      const unknown = conflictRow('Checking for conflicts');
      expect(unknown.querySelector('.bg-alert-ink')).not.toBeNull();
      expect(unknown.querySelector('.animate-spin')).toBeNull();
      expect(
        container.querySelector<HTMLButtonElement>('[aria-label="Merge"]')
          ?.disabled
      ).toBe(false);
      expect(
        container.querySelector('[data-slot="card-header"]')?.textContent
      ).toContain('Ready to merge');
      setPage({ ...sample, mergeState: undefined });
      expect(conflictRow('Checking for conflicts')).not.toBeNull();
      setPage({
        ...sample,
        mergeState: 'conflicting',
        conflictingFiles: ['src/example.ts'],
      });
      expect(container.textContent).toContain('Conflicts with main');
      expect(container.textContent).toContain('src/example.ts');
      expect(container.textContent).not.toContain('Checking for conflicts');
      expect(container.textContent).not.toContain('No conflicts');
      expect(
        container.querySelector<HTMLButtonElement>('[aria-label="Merge"]')
          ?.disabled
      ).toBe(true);
      setPage({
        ...sample,
        pullRequest: {
          ...sample.pullRequest,
          checks: [check('Failure', 'completed', 'failure')],
        },
      });
      expect(conflictRow('No conflicts with main')).not.toBeNull();
      expect(
        container.querySelector('[data-slot="card-header"]')?.textContent
      ).toContain('1 check failed');
      expect(container.textContent).toContain('Failure');
      expect(
        container.querySelector<HTMLButtonElement>('[aria-label="Merge"]')
          ?.disabled
      ).toBe(true);
      for (const status of ['merged', 'closed'] as const) {
        setPage({ ...sample, pullRequest: { ...sample.pullRequest, status } });
        expect(container.querySelector('[data-slot="card"]')).toBeNull();
        expect(container.textContent).not.toContain('No conflicts');
      }
    } finally {
      dispose();
      container.remove();
    }
  });
});

describe('Trial D reviewer ordering', () => {
  it('orders by review state then name without mutating received records', () => {
    const reviewers = [
      { githubUserId: '1', login: 'zeta', state: 'approved' as const },
      { githubUserId: '2', login: 'delta', state: 'dismissed' as const },
      { githubUserId: '3', login: 'gamma', state: 'requested' as const },
      { githubUserId: '4', login: 'alpha', state: 'approved' as const },
      { githubUserId: '5', login: 'beta', state: 'commented' as const },
      {
        githubUserId: '6',
        login: 'epsilon',
        state: 'changes_requested' as const,
      },
    ];
    expect(
      orderPrReviewers(reviewers).map((reviewer) => reviewer.githubUserId)
    ).toEqual(['6', '4', '1', '5', '3', '2']);
    expect(reviewers[0].githubUserId).toBe('1');
  });
});

describe('empty check triggers', () => {
  it('opens an empty checks overlay and updates it when checks arrive', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const sample = samplePrPage();
    const [checks, setChecks] = createSignal<typeof CHECKS>([]);
    const [open, setOpen] = createSignal(false);
    const page = () => ({
      ...sample,
      checks: summarizeChecks(checks()),
      pullRequest: { ...sample.pullRequest, checks: checks() },
    });
    const dispose = render(
      () => [
        createComponent(PrChecksStatusIcon, {
          get page() {
            return page();
          },
          onClick: () => setOpen(true),
        }),
        createComponent(PrChecksDialog, {
          get page() {
            return page();
          },
          get open() {
            return open();
          },
          onOpenChange: setOpen,
        }),
      ],
      container
    );
    try {
      const button = container.querySelector('button');
      if (!button) throw new Error('Missing checks trigger');
      button.click();
      expect(open()).toBe(true);
      expect(document.querySelector('[role="dialog"]')?.textContent).toContain(
        'No checks'
      );
      setChecks([check('Completed', 'completed', 'success')]);
      expect(within(document.body).queryByText('Completed')).not.toBeNull();
    } finally {
      dispose();
      container.remove();
    }
  });
});

it.each([
  ['desktop', false],
  ['phone', false],
  ['desktop', true],
  ['phone', true],
] as const)(
  'keeps the %s file island useful without production review writes (initial unviewed: %s)',
  (surface, initialUnviewed) => {
    const container = document.createElement('div');
    document.body.append(container);
    const [viewed, setViewed] = createSignal<string[] | undefined>();
    const [canMark, setCanMark] = createSignal(false);
    const [canSubmit, setCanSubmit] = createSignal(false);
    const onFiles = vi.fn();
    const onReview = vi.fn();
    let changes!: ReturnType<typeof useChanges>;
    const onFile = vi.fn((path: string) => changes.review.activate(path));
    const dispose = render(() => {
      const source = createSamplePrPage();
      return createComponent(PrPageProvider, {
        value: {
          ...source,
          page: () => ({ ...source.page()!, viewedFiles: viewed() }),
          actions: {
            ...source.actions,
            markViewed: { ...source.actions.markViewed, available: canMark },
            submitReview: {
              ...source.actions.submitReview,
              available: canSubmit,
            },
          },
        },
        get children() {
          return createComponent(ChangesProvider, {
            context: {
              source: source.changesSource,
              host: {
                scopeKey: () => undefined,
                pullRequestUrl: () => undefined,
                openExternal: () => undefined,
                copyText: async () => true,
                notify: () => undefined,
              },
            },
            storage: {
              getItem: () => null,
              setItem: () => undefined,
              removeItem: () => undefined,
            },
            get children() {
              changes = useChanges();
              return surface === 'desktop'
                ? createComponent(PrReviewIsland, {})
                : createComponent(PrPhoneReviewIslandContent, {
                    onFiles,
                    onReview,
                    onFile,
                  });
            },
          });
        },
      });
    }, container);
    try {
      changes.layout.close();
      expect(within(container).queryAllByRole('button')).toHaveLength(0);
      changes.layout.open();
      const paths = changes.model.files().map((file) => file.path);
      expect(paths.length).toBeGreaterThanOrEqual(3);
      expect(within(container).getAllByRole('button')).toHaveLength(
        surface === 'phone' ? 4 : 3
      );
      const trigger = within(container).getByRole('button', {
        name: t('prPage.filePositionLabel', { count: 1, total: paths.length }),
      });
      expect(
        within(container)
          .getByRole('button', { name: t('prPage.previousFileAll') })
          .hasAttribute('disabled')
      ).toBe(true);
      expect(changes.review.active()).toBeUndefined();
      if (initialUnviewed) {
        setViewed([paths[1]]);
        setCanMark(true);
        fireEvent.click(
          within(container).getByRole('button', { name: t('prPage.nextFile') })
        );
        expect(changes.review.active()).toBe(paths[0]);
        setCanMark(false);
      }
      fireEvent.click(
        within(container).getByRole('button', { name: t('prPage.nextFileAll') })
      );
      expect(changes.review.active()).toBe(paths[1]);
      if (surface === 'phone') {
        expect(onFile).toHaveBeenLastCalledWith(paths[1]);
        fireEvent.click(trigger);
        expect(onFiles).toHaveBeenCalledOnce();
      }
      setViewed([paths[1]]);
      setCanMark(true);
      changes.review.activate(paths[0]);
      expect(within(container).getAllByRole('button')).toHaveLength(
        surface === 'phone' ? 4 : 3
      );
      fireEvent.click(
        within(container).getByRole('button', { name: t('prPage.nextFile') })
      );
      expect(changes.review.active()).toBe(paths[2]);
      setCanMark(false);
      changes.review.activate(paths[0]);
      fireEvent.click(
        within(container).getByRole('button', { name: t('prPage.nextFileAll') })
      );
      expect(changes.review.active()).toBe(paths[1]);
      setCanSubmit(true);
      expect(within(container).getAllByRole('button')).toHaveLength(
        surface === 'phone' ? 5 : 4
      );
      if (surface === 'phone') {
        fireEvent.click(
          within(container).getByRole('button', { name: t('prPage.review') })
        );
        expect(onReview).toHaveBeenCalledOnce();
      }
      changes.layout.close();
      expect(within(container).queryAllByRole('button')).toHaveLength(0);
    } finally {
      dispose();
      container.remove();
    }
  }
);

describe('normalized PR page projection', () => {
  it.each(['changes_requested', 'review_required'] as const)(
    'honors aggregate %s without inventing reviewer identities',
    (reviewDecision) => {
      const page = samplePrPage('open');
      const pullRequest = {
        ...page.pullRequest,
        draft: false,
        checks: [],
        reviewDecision,
      };
      const projected = adaptPrPage(
        { id: page.id, prRef: page.prRef, pullRequest },
        page.changes
      );
      expect(projected.reviewers).toBeUndefined();
      expect(prPageReadyToMerge(pullRequest)).toBe(false);
      expect(prMergeState(projected).blocker).toBe(
        reviewDecision === 'changes_requested'
          ? 'changes-requested'
          : 'review-requested'
      );
      expect(prMergeState(projected).requester).toBeUndefined();
    }
  );
  it('renders the stored stack before identity context resolves and opens its record ids directly', async () => {
    const page = samplePrPage('open');
    const stack: CodeReviewStack = {
      id: 'stack',
      source: 'provider_native',
      position: 1,
      items: [
        {
          providerId: 'first',
          macroPrId: page.id,
          number: 7,
          title: 'Current',
          status: 'open',
          url: page.pullRequest.url,
        },
        {
          providerId: 'second',
          macroPrId: 'next-pr',
          number: 8,
          title: 'Next',
          status: 'draft',
          url: 'https://github.com/owner/repo/pull/8',
        },
        {
          providerId: 'third',
          number: 9,
          title: 'Unsynced',
          status: 'open',
          url: 'https://github.com/owner/repo/pull/9',
        },
      ],
    };
    const data = {
      id: page.id,
      prRef: page.prRef,
      pullRequest: { ...page.pullRequest, name: 'Normalized title' },
      authorGithubUserId: '100',
      requestedReviewers: [{ githubUserId: '101', login: 'reviewer' }],
      stack,
    };
    const projected = adaptPrPage(data, page.changes, undefined, 'viewer', {
      mergeState: 'conflicting',
      linkedMacroUsers: { '101': 'viewer' },
    });
    expect(projected.pullRequest).toBe(data.pullRequest);
    expect(projected.pullRequest.name).toBe('Normalized title');
    expect(projected.mergeState).toBe('conflicting');
    expect(projected.viewerGithubUserId).toBe('101');
    expect(projected.viewerIsReviewer).toBe(true);
    expect(projected.stack).toMatchObject({
      id: 'stack',
      position: 1,
      total: 3,
    });
    expect(projected.stack?.items.map(({ id }) => id)).toEqual([
      page.id,
      'next-pr',
      'provider:third',
    ]);
    expect(projected.stack?.items[2].macroPrId).toBeUndefined();
    expect(projected.stack?.items[2].url).toBe(
      'https://github.com/owner/repo/pull/9'
    );
    const withoutContext = adaptPrPage(data, page.changes, undefined, 'viewer');
    expect(withoutContext.pullRequest).toBe(data.pullRequest);
    expect(withoutContext.stack).toEqual(projected.stack);
    expect(withoutContext.stack?.items[0].id).toBe(page.id);
    const opened: string[] = [];
    const resolve = vi.fn(async () => undefined);
    const { navigation, dispose } = createRoot((dispose) => ({
      dispose,
      navigation: createPrStackNavigation({
        page: () => withoutContext,
        account: () => 'viewer',
        resolve,
        open: (id) => opened.push(id),
        unavailable: () => {
          throw new Error(
            'Stored identities must navigate without another read'
          );
        },
      }),
    }));
    try {
      const items = withoutContext.stack?.items.slice(0, 2);
      if (!items || items.length !== 2)
        throw new Error('Expected stored records');
      for (const item of items) await navigation.open(item);
      expect(opened).toEqual([page.id, 'next-pr']);
      expect(resolve).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
    const removed = adaptPrPage(
      { ...data, stack: undefined },
      page.changes,
      undefined,
      'viewer'
    );
    expect(removed.stack).toBeUndefined();
    expect(withoutContext.viewerGithubUserId).toBeUndefined();
  });
});
