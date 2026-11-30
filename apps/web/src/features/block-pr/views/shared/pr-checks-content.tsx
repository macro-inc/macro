import { t } from '@app/lib/i18n';
import { CheckStateIcon } from '@entity/composed/list-entity/foreign';
import CaretDown from '@icon/system/regular/caret-down.svg';
import CaretRight from '@icon/system/regular/caret-right.svg';
import type { GithubPullRequestCheckRun } from '@service-storage/generated/schemas';
import { Button, cn, Layer, type TabOption, Tabs } from '@ui';
import { createMemo, createUniqueId, For, Show } from 'solid-js';
import type { CheckOutcome } from '../../data/checks';

import type { PrCheckFilter } from '../../primitives/create-pr-checks-view';
import { PrCheckRunRow } from './pr-check-run-row';

export type { PrCheckFilter } from '../../primitives/create-pr-checks-view';
export type PrChecksContentProps = {
  groups: Record<CheckOutcome, GithubPullRequestCheckRun[]>;
  filter: PrCheckFilter;
  onFilterChange: (filter: PrCheckFilter) => void;
  groupOpen: (outcome: CheckOutcome) => boolean;
  toggleGroup: (outcome: CheckOutcome) => void;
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

export function PrChecksGroups(
  props: PrChecksContentProps & { sheet?: boolean }
) {
  const visibleGroups = () =>
    CHECK_GROUPS.filter(
      (outcome) =>
        (props.filter === 'all' || props.filter === outcome) &&
        props.groups[outcome].length > 0
    );
  const emptyMessage = () => {
    if (props.filter === 'failed') return t('prPage.noFailingChecks');
    if (props.filter === 'pending') return t('prPage.noRunningChecks');
    if (props.filter === 'passed') return t('prPage.noPassedChecks');
    return t('prPage.noChecks');
  };
  return (
    <div
      class={cn(
        'flex min-h-0 flex-1 flex-col',
        props.sheet ? 'gap-4' : 'gap-2'
      )}
    >
      <For
        each={visibleGroups()}
        fallback={
          <div class="flex min-h-24 flex-1 items-center justify-center px-2 text-center text-sm text-ink-muted">
            {emptyMessage()}
          </div>
        }
      >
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
                <Show
                  when={props.sheet}
                  fallback={
                    <button
                      type="button"
                      aria-expanded={open()}
                      aria-controls={open() ? id : undefined}
                      onClick={() => props.toggleGroup(outcome)}
                      class="flex h-8 w-full items-center gap-2 rounded-md px-2 text-left not-touch:hover:overlay-hover not-touch:active:overlay-active focus-visible:outline-2 focus-visible:outline-edge-focus"
                    >
                      <CaretDown
                        class={cn(
                          'size-3 shrink-0 text-ink-muted',
                          !open() && '-rotate-90'
                        )}
                      />
                      <span
                        class={cn(
                          'text-sm font-medium',
                          outcome === 'failed'
                            ? 'text-failure-ink'
                            : 'text-ink-muted'
                        )}
                      >
                        {groupLabel(outcome)}
                      </span>
                      <span class="text-xs text-ink-extra-muted tabular-nums">
                        {props.groups[outcome].length}
                      </span>
                    </button>
                  }
                >
                  <Button
                    variant="row"
                    size="sheet-row"
                    fullWidth
                    aria-expanded={open()}
                    aria-controls={open() ? id : undefined}
                    onClick={() => props.toggleGroup(outcome)}
                    class="justify-start gap-3 rounded-[1.25rem] px-3 text-left"
                  >
                    <CheckStateIcon
                      state={checkState(outcome)}
                      circle
                      size="lg"
                      animated={false}
                    />
                    <span
                      class={cn(
                        'min-w-0 flex-1 truncate text-sm font-medium',
                        outcome === 'failed'
                          ? 'text-failure-ink'
                          : 'text-ink-muted'
                      )}
                    >
                      {groupLabel(outcome)}
                    </span>
                    <span class="text-xs text-ink-extra-muted tabular-nums">
                      {props.groups[outcome].length}
                    </span>
                    <CaretRight
                      class={cn(
                        'size-4 shrink-0 text-ink-muted',
                        open() && 'rotate-90'
                      )}
                    />
                  </Button>
                </Show>
                <Show when={open()}>
                  <div id={id} class="flex flex-col gap-0.5">
                    <For each={props.groups[outcome]}>
                      {(check) => (
                        <PrCheckRunRow
                          check={check}
                          density={props.sheet ? 'touch' : 'dialog'}
                        />
                      )}
                    </For>
                  </div>
                </Show>
              </section>
            </Layer>
          );
        }}
      </For>
    </div>
  );
}
