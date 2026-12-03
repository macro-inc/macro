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
  name: string;
  checks: { check: GithubPullRequestCheckRun; displayName: string }[];
};

/** Split only the first caller-job separator; preserve provider order and full wire names. */
export function groupChecksByJob(
  checks: readonly GithubPullRequestCheckRun[]
): {
  jobs: CheckJobGroup[];
  ungrouped: GithubPullRequestCheckRun[];
} {
  const jobs = new Map<string, CheckJobGroup>();
  const ungrouped: GithubPullRequestCheckRun[] = [];
  for (const check of checks) {
    const separator = check.name.indexOf(' / ');
    if (separator <= 0) {
      ungrouped.push(check);
      continue;
    }
    const name = check.name.slice(0, separator);
    let group = jobs.get(name);
    if (!group) {
      group = { name, checks: [] };
      jobs.set(name, group);
    }
    group.checks.push({
      check,
      displayName: check.name.slice(separator + 3) || check.name,
    });
  }
  return { jobs: [...jobs.values()], ungrouped };
}
