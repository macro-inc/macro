import { beginInteraction } from '@app/observability/flow';
import { type Accessor, createMemo } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import { type CheckOutcome, groupChecks } from '../data/checks';

export type PrCheckFilter = 'all' | Exclude<CheckOutcome, 'other'>;

/** Reactive check-view props shared by overlays and in-drawer navigation. */
export function createPrChecksView(
  checks: Accessor<PrPageReadModel['pullRequest']['checks']>
) {
  const groups = createMemo(() => groupChecks(checks() ?? []));
  const [state, setState] = createStore<{
    filter: PrCheckFilter;
    expanded: Partial<Record<CheckOutcome, boolean>>;
    expandedJobs: Record<string, boolean | undefined>;
  }>({ filter: 'all', expanded: {}, expandedJobs: {} });
  const groupOpen = (outcome: CheckOutcome) => state.expanded[outcome] ?? true;
  const jobOpen = (outcome: CheckOutcome, name: string) =>
    state.expandedJobs[`${outcome}:${name}`] ?? outcome === 'failed';
  return {
    get groups() {
      return groups();
    },
    get filter() {
      return state.filter;
    },
    onFilterChange(filter: PrCheckFilter) {
      const interaction = beginInteraction('pr.checks.filter');
      try {
        setState('filter', filter);
      } finally {
        interaction.end();
      }
    },
    groupOpen,
    toggleGroup(outcome: CheckOutcome) {
      setState('expanded', outcome, !groupOpen(outcome));
    },
    jobOpen,
    toggleJob(outcome: CheckOutcome, name: string) {
      setState('expandedJobs', `${outcome}:${name}`, !jobOpen(outcome, name));
    },
  };
}
