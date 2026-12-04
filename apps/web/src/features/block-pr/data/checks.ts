import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';

/** Finished conclusions that fail the head commit. */
export const FAILING_CHECK_CONCLUSIONS: ReadonlySet<string> = new Set([
  'failure',
  'timed_out',
  'cancelled',
  'action_required',
  'startup_failure',
]);

export type CheckOutcome = 'failed' | 'pending' | 'passed' | 'other';

export type ChecksSummary = Record<Exclude<CheckOutcome, 'other'>, number>;

export function checkOutcome(check: GithubPullRequestCheckRun): CheckOutcome {
  if (check.conclusion) {
    if (check.conclusion === 'success') return 'passed';
    return FAILING_CHECK_CONCLUSIONS.has(check.conclusion) ? 'failed' : 'other';
  }
  if (check.status !== 'completed' && !check.completedAt) return 'pending';
  return 'other';
}

export function summarizeChecks(
  checks: GithubPullRequestCheckRun[]
): ChecksSummary {
  const summary: ChecksSummary = { failed: 0, pending: 0, passed: 0 };
  for (const check of checks) {
    const outcome = checkOutcome(check);
    if (outcome !== 'other') summary[outcome] += 1;
  }
  return summary;
}

const OUTCOME_ORDER: Record<CheckOutcome, number> = {
  failed: 0,
  pending: 1,
  passed: 2,
  other: 2,
};

/** Failed checks first, then pending ones, each group in GitHub's order. */
export function orderChecks(
  checks: GithubPullRequestCheckRun[]
): GithubPullRequestCheckRun[] {
  return [...checks].sort(
    (a, b) => OUTCOME_ORDER[checkOutcome(a)] - OUTCOME_ORDER[checkOutcome(b)]
  );
}

/** Preserve neutral/skipped runs without counting them as successful checks. */
export function groupChecks(
  checks: readonly GithubPullRequestCheckRun[]
): Record<CheckOutcome, GithubPullRequestCheckRun[]> {
  const groups: Record<CheckOutcome, GithubPullRequestCheckRun[]> = {
    failed: [],
    pending: [],
    passed: [],
    other: [],
  };
  for (const check of checks) groups[checkOutcome(check)].push(check);
  return groups;
}

export type CheckJobGroup = {
  /** An empty name is the single group for checks without a job prefix. */
  name: string;
  outcome: CheckOutcome;
  checks: { check: GithubPullRequestCheckRun; displayName: string }[];
};

/** Group once by job, prioritizing failed/running work and keeping ungrouped checks last. */
export function groupChecksByJob(
  checks: readonly GithubPullRequestCheckRun[]
): CheckJobGroup[] {
  const jobs = new Map<string, CheckJobGroup>();
  for (const check of checks) {
    const separator = check.name.indexOf(' / ');
    const name = separator > 0 ? check.name.slice(0, separator) : '';
    const outcome = checkOutcome(check);
    let group = jobs.get(name);
    if (!group) {
      group = { name, outcome, checks: [] };
      jobs.set(name, group);
    }
    if (
      OUTCOME_ORDER[outcome] < OUTCOME_ORDER[group.outcome] ||
      (outcome === 'passed' && group.outcome === 'other')
    ) {
      group.outcome = outcome;
    }
    group.checks.push({
      check,
      displayName: name
        ? check.name.slice(separator + 3) || check.name
        : check.name,
    });
  }
  const groups = [...jobs.values()];
  for (const group of groups) {
    group.checks.sort(
      (a, b) =>
        OUTCOME_ORDER[checkOutcome(a.check)] -
        OUTCOME_ORDER[checkOutcome(b.check)]
    );
  }
  return groups.sort((a, b) => {
    if (a.name === '') return 1;
    if (b.name === '') return -1;
    return OUTCOME_ORDER[a.outcome] - OUTCOME_ORDER[b.outcome];
  });
}
