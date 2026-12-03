import { t } from '@app/lib/i18n';
import { CheckStateIcon } from '@entity/composed/list-entity/foreign';
import CaretRight from '@icon/system/regular/caret-right.svg';
import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';
import { Button, cn, Layer, type TabOption, Tabs } from '@ui';
import { createMemo, createUniqueId, For, Show } from 'solid-js';
import { type CheckOutcome, groupChecksByJob } from '../../data/checks';

import type { PrCheckFilter } from '../../primitives/create-pr-checks-view';
import { PrCheckRunRow } from './pr-check-run-row';

export type { PrCheckFilter } from '../../primitives/create-pr-checks-view';
export type PrChecksContentProps = {
  groups: Record<CheckOutcome, GithubPullRequestCheckRun[]>;
  filter: PrCheckFilter;
  onFilterChange: (filter: PrCheckFilter) => void;
  groupOpen: (outcome: CheckOutcome) => boolean;
  toggleGroup: (outcome: CheckOutcome) => void;
  jobOpen: (outcome: CheckOutcome, name: string) => boolean;
  toggleJob: (outcome: CheckOutcome, name: string) => void;
};

export type PrChecksOverlayProps = PrChecksContentProps & {
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
};

const CHECK_GROUPS = ['failed', 'pending', 'passed', 'other'] as const;

function groupLabel(outcome: CheckOutcome) {
  if (outcome === 'failed') return t('prPage.failing');
  if (outcome === 'pending') return t('prPage.running');
  if (outcome === 'passed') return t('prPage.passed');
  return t('prPage.other');
}

function checkState(outcome: CheckOutcome) {
  if (outcome === 'failed') return 'failure';
  if (outcome === 'pending') return 'running';
  if (outcome === 'passed') return 'success';
  return 'skipped';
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
          {CHECK_GROUPS.reduce(
            (total, group) => total + props.groups[group].length,
            0
          )}
        </span>
      ),
    },
    ...(['failed', 'pending', 'passed'] as const).map((outcome) => ({
      value: outcome,
      label: groupLabel(outcome),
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

function PrChecksDisclosure(props: {
  label: string;
  count: number;
  open: boolean;
  controls: string;
  onToggle: () => void;
  sheet?: boolean;
  outcome?: CheckOutcome;
}) {
  return (
    <Button
      variant={props.sheet ? 'row' : 'ghost'}
      size={props.sheet ? 'sheet-row' : 'sm'}
      fullWidth
      aria-expanded={props.open}
      aria-controls={props.open ? props.controls : undefined}
      onClick={props.onToggle}
      class={cn(
        'justify-start gap-2 rounded-md px-2 text-left',
        props.sheet && 'gap-3 rounded-[1.25rem] px-3'
      )}
    >
      <Show when={props.outcome}>
        {(outcome) => (
          <CheckStateIcon
            state={checkState(outcome())}
            circle
            size={props.sheet ? 'lg' : 'md'}
            animated={false}
          />
        )}
      </Show>
      <span
        class={cn(
          'min-w-0 flex-1 truncate text-sm font-medium text-ink-muted',
          props.outcome === 'failed' && 'text-failure-ink'
        )}
      >
        {props.label}
      </span>
      <span class="shrink-0 text-xs text-ink-extra-muted tabular-nums">
        {props.count}
      </span>
      <CaretRight
        class={cn('size-4 shrink-0 text-ink-muted', props.open && 'rotate-90')}
      />
    </Button>
  );
}

function PrChecksJobs(
  props: PrChecksContentProps & { sheet?: boolean; outcome: CheckOutcome }
) {
  const partition = createMemo(() =>
    groupChecksByJob(props.groups[props.outcome])
  );
  return (
    <div class="flex min-w-0 flex-col gap-1">
      <For each={partition().jobs}>
        {(job) => {
          const id = createUniqueId();
          const open = () => props.jobOpen(props.outcome, job.name);
          return (
            <section role="group" aria-label={job.name} class="min-w-0">
              <PrChecksDisclosure
                label={job.name}
                count={job.checks.length}
                sheet={props.sheet}
                open={open()}
                controls={id}
                onToggle={() => props.toggleJob(props.outcome, job.name)}
              />
              <Show when={open()}>
                <div id={id} class="flex min-w-0 flex-col gap-0.5 pl-2">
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
              </Show>
            </section>
          );
        }}
      </For>
      <Show when={partition().ungrouped.length > 0}>
        <div class="flex min-w-0 flex-col gap-0.5 pl-2">
          <For each={partition().ungrouped}>
            {(check) => (
              <PrCheckRunRow
                check={check}
                density={props.sheet ? 'touch' : 'dialog'}
              />
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

export function PrChecksGroups(
  props: PrChecksContentProps & { sheet?: boolean }
) {
  const selected = () => (props.filter === 'all' ? undefined : props.filter);
  const visibleGroups = () =>
    CHECK_GROUPS.filter((outcome) => props.groups[outcome].length > 0);
  const emptyMessage = () => {
    if (props.filter === 'failed') return t('prPage.noFailingChecks');
    if (props.filter === 'pending') return t('prPage.noRunningChecks');
    if (props.filter === 'passed') return t('prPage.noPassedChecks');
    return t('prPage.noChecks');
  };
  const empty = () => (
    <div class="flex min-h-24 flex-1 items-center justify-center px-2 text-center text-sm text-ink-muted">
      {emptyMessage()}
    </div>
  );
  return (
    <div
      class={cn('flex grow shrink-0 flex-col', props.sheet ? 'gap-4' : 'gap-2')}
    >
      <Show
        when={selected()}
        fallback={
          <For each={visibleGroups()} fallback={empty()}>
            {(outcome) => {
              const id = createUniqueId();
              const open = () => props.groupOpen(outcome);
              return (
                <Layer offset={props.sheet ? 1 : 0}>
                  <section
                    role="group"
                    aria-label={groupLabel(outcome)}
                    class={cn(
                      'min-w-0 shrink-0',
                      props.sheet && 'rounded-3xl bg-surface p-1'
                    )}
                  >
                    <PrChecksDisclosure
                      label={groupLabel(outcome)}
                      count={props.groups[outcome].length}
                      sheet={props.sheet}
                      outcome={outcome}
                      open={open()}
                      controls={id}
                      onToggle={() => props.toggleGroup(outcome)}
                    />
                    <Show when={open()}>
                      <div id={id} class="min-w-0 pl-2">
                        <PrChecksJobs {...props} outcome={outcome} />
                      </div>
                    </Show>
                  </section>
                </Layer>
              );
            }}
          </For>
        }
      >
        {(outcome) => (
          <Show when={props.groups[outcome()].length > 0} fallback={empty()}>
            <PrChecksJobs {...props} outcome={outcome()} />
          </Show>
        )}
      </Show>
    </div>
  );
}
