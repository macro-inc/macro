import { t } from '@app/lib/i18n';
import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';
import { Tooltip } from '@ui';
import { createMemo, For } from 'solid-js';
import { groupChecks } from '../../data/checks';

export function prChecksSummaryLabel(
  checks: readonly GithubPullRequestCheckRun[]
) {
  const groups = groupChecks(checks);
  return t('prPage.checksBreakdown', {
    passed: groups.passed.length,
    failed: groups.failed.length,
    running: groups.pending.length,
    skipped: groups.other.length,
  });
}

/** One status ring and accessible breakdown for every PR checks header. */
export function PrChecksSummary(props: {
  checks: readonly GithubPullRequestCheckRun[];
}) {
  const segments = createMemo(() => {
    const groups = groupChecks(props.checks);
    const states = [
      { count: groups.passed.length, color: 'var(--color-success)' },
      { count: groups.failed.length, color: 'var(--color-failure)' },
      { count: groups.pending.length, color: 'var(--color-alert-ink)' },
      {
        count: groups.other.length,
        color: 'var(--color-ink-muted)',
      },
    ];
    let offset = 0;
    return states
      .map((state) => {
        const segment = { ...state, offset };
        offset += state.count;
        return segment;
      })
      .filter((segment) => segment.count > 0);
  });
  const total = () => Math.max(1, props.checks.length);
  const label = () => prChecksSummaryLabel(props.checks);
  return (
    <Tooltip as="span" label={label()} class="shrink-0">
      <svg
        role="img"
        aria-label={label()}
        viewBox="0 0 20 20"
        class="size-4.5 shrink-0 -rotate-90"
      >
        <circle
          cx="10"
          cy="10"
          r="7"
          fill="none"
          stroke-width="4"
          class="stroke-edge-muted"
        />
        <For each={segments()}>
          {(segment) => (
            <circle
              cx="10"
              cy="10"
              r="7"
              fill="none"
              stroke-width="4"
              pathLength={total()}
              stroke={segment.color}
              stroke-dasharray={`${segment.count} ${total() - segment.count}`}
              stroke-dashoffset={-segment.offset}
            />
          )}
        </For>
      </svg>
    </Tooltip>
  );
}
