import { beginInteraction } from '@app/observability/flow';
import { type Accessor, createMemo } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PrPageReadModel } from '../context/pr-page-read-model';
import {
  type CheckOutcome,
  groupChecks,
  groupChecksByJob,
} from '../data/checks';

export type PrCheckFilter = 'all' | Exclude<CheckOutcome, 'other'>;

/** Reactive check-view props shared by overlays and in-drawer navigation. */
export function createPrChecksView(
  checks: Accessor<PrPageReadModel['pullRequest']['checks']>
) {
  const groups = createMemo(() => groupChecks(checks() ?? []));
  const [state, setState] = createStore<{
    filter: PrCheckFilter;
    collapsedJobs: string[];
  }>({ filter: 'all', collapsedJobs: [] });
  const jobs = createMemo(() =>
    groupChecksByJob(
      state.filter === 'all' ? (checks() ?? []) : groups()[state.filter]
    )
  );
  const jobOpen = (name: string) => !state.collapsedJobs.includes(name);
  return {
    get groups() {
      return groups();
    },
    get jobs() {
      return jobs();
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
    jobOpen,
    toggleJob(name: string) {
      setState('collapsedJobs', (collapsed) =>
        collapsed.includes(name)
          ? collapsed.filter((job) => job !== name)
          : [...collapsed, name]
      );
    },
  };
}
