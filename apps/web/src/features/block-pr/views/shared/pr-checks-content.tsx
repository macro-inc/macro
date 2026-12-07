import { t } from '@app/lib/i18n';
import { CheckStateIcon } from '@entity/composed/list-entity/foreign';
import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';
import { cn, Layer, type TabOption, Tabs } from '@ui';
import { createMemo, For } from 'solid-js';
import type { CheckJobGroup, CheckOutcome } from '../../data/checks';

import type { PrCheckFilter } from '../../primitives/create-pr-checks-view';
import { PrCheckRunRow } from './pr-check-run-row';
import { PrDetailsSection } from './pr-details-section';

export type { PrCheckFilter } from '../../primitives/create-pr-checks-view';
export type PrChecksContentProps = {
  groups: Record<CheckOutcome, GithubPullRequestCheckRun[]>;
  jobs: CheckJobGroup[];
  filter: PrCheckFilter;
  onFilterChange: (filter: PrCheckFilter) => void;
  jobOpen: (name: string) => boolean;
  toggleJob: (name: string) => void;
};

export type PrChecksOverlayProps = PrChecksContentProps & {
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
};

const CHECK_OUTCOMES = ['failed', 'pending', 'passed', 'other'] as const;

function filterLabel(outcome: Exclude<CheckOutcome, 'other'>) {
  if (outcome === 'failed') return t('prPage.failing');
  if (outcome === 'pending') return t('prPage.running');
  return t('prPage.passed');
}

function FailingIcon() {
  return <CheckStateIcon state="failure" circle size="xs" />;
}
function RunningIcon() {
  return <CheckStateIcon state="running" circle size="xs" animated={false} />;
}
function PassedIcon() {
  return <CheckStateIcon state="success" circle size="xs" />;
}

export function PrChecksTabs(
  props: PrChecksContentProps & { sheet?: boolean }
) {
  const options = createMemo<TabOption<PrCheckFilter>[]>(() => [
    {
      value: 'all',
      label: t('prPage.allChecks'),
      accessory: (
        <span class="text-xs text-ink-extra-muted tabular-nums">
          {CHECK_OUTCOMES.reduce(
            (total, group) => total + props.groups[group].length,
            0
          )}
        </span>
      ),
    },
    ...(['failed', 'pending', 'passed'] as const).map((outcome) => ({
      value: outcome,
      label: filterLabel(outcome),
      icon: props.sheet
        ? undefined
        : { failed: FailingIcon, pending: RunningIcon, passed: PassedIcon }[
            outcome
          ],
      accessory: (
        <span class="text-xs text-ink-extra-muted tabular-nums">
          {props.groups[outcome].length}
        </span>
      ),
    })),
  ]);
  return (
    <Tabs
      aria-label={t('prPage.checkFilters')}
      variant="grouped"
      size="sm"
      touch="grouped"
      fullWidth={props.sheet}
      options={options()}
      value={props.filter}
      onChange={props.onFilterChange}
    />
  );
}

export function PrChecksGroups(
  props: PrChecksContentProps & { sheet?: boolean }
) {
  const emptyMessage = () => {
    if (props.filter === 'failed') return t('prPage.noFailingChecks');
    if (props.filter === 'pending') return t('prPage.noRunningChecks');
    if (props.filter === 'passed') return t('prPage.noPassedChecks');
    return t('prPage.noChecks');
  };
  return (
    <div
      class={cn(
        'flex grow shrink-0 flex-col',
        props.sheet ? 'gap-4 [--sidebar-row-height:2.75rem]' : 'gap-2'
      )}
    >
      <For
        each={props.jobs}
        fallback={
          <div class="flex min-h-24 flex-1 items-center justify-center px-2 text-center text-sm text-ink-muted">
            {emptyMessage()}
          </div>
        }
      >
        {(job) => (
          <Layer offset={props.sheet ? 1 : 0}>
            <section
              role="group"
              aria-label={job.name || t('prPage.other')}
              class={cn(
                'min-w-0 shrink-0',
                props.sheet && 'rounded-3xl bg-surface p-1'
              )}
            >
              <PrDetailsSection
                title={job.name || t('prPage.other')}
                count={job.checks.length}
                open={props.jobOpen(job.name)}
                onOpenChange={() => props.toggleJob(job.name)}
              >
                <div class="flex min-w-0 flex-col gap-0.5">
                  <For each={job.checks}>
                    {(entry) => (
                      <PrCheckRunRow
                        check={entry.check}
                        displayName={entry.displayName}
                        density={props.sheet ? 'touch' : 'dialog'}
                      />
                    )}
                  </For>
                </div>
              </PrDetailsSection>
            </section>
          </Layer>
        )}
      </For>
    </div>
  );
}
