import { t } from '@app/lib/i18n';
import { createNaturalTime } from '@core/natural-time/create-natural-time';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { Popover } from '@kobalte/core/popover';
import type { TimeEntryFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { Dropdown } from '@ui';
import {
  createMemo,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { EntryForm } from '../components/entry-form';
import { LogTimeInput, QuickLengths } from '../components/log-time-input';
import { PlannedList } from '../components/planned-list';
import { TimePill } from '../components/time-pill';
import { TimerControl } from '../components/timer-control';
import { useTimeTracking } from '../context/time-tracking-context';
import { localDay } from '../core/entry-days';
import type { TimeEntryValues } from '../core/entry-values';
import type { PlanOption } from '../core/plan-phrase';
import { hasStarted } from '../core/planned-days';
import { planChoicesFor } from '../primitives/create-plan-options';
import { createTaskPlanning } from '../primitives/create-task-planning';
import { createTaskTime } from '../primitives/create-task-time';
import type { PlannedSession } from '../queries/planned-sessions';
import { EntriesSection } from './shared/entries-section';
import { reportWrite } from './shared/report-write';
import type { TaskTimeViewProps } from './shared/task-time-props';
import { createTimerActions } from './shared/timer-actions';

/** The panel's field; it reads typed times only once the panel is open. */
function PanelLogInput(props: {
  today: string;
  planning: boolean;
  onLog: (minutes: number, day: string) => void;
  onCustom: (minutes: number) => void;
  onPlan: (option: PlanOption) => void;
}): JSX.Element {
  const naturalTime = createMemo(() =>
    props.planning ? createNaturalTime() : undefined
  );
  const plan = () => {
    const reader = naturalTime();
    if (!reader) return undefined;
    return {
      choices: (text: string) => planChoicesFor(text, reader()),
      onPlan: props.onPlan,
    };
  };
  return (
    <LogTimeInput
      today={props.today}
      onLog={props.onLog}
      onCustom={props.onCustom}
      plan={plan()}
    />
  );
}

type Mode =
  | { kind: 'list' }
  | { kind: 'new'; minutes?: number }
  | { kind: 'edit'; entry: TimeEntryFieldsFragment };

/** The Time pill and its popover, on desktop. */
export function TaskTimeDesktop(props: TaskTimeViewProps): JSX.Element {
  const [open, setOpen] = createSignal(false);
  const [mode, setMode] = createSignal<Mode>({ kind: 'list' });
  // Entries load when the panel first opens; the pill reads the total from
  // the task.
  const [opened, setOpened] = createSignal(false);
  const time = createTaskTime(() => (opened() ? props.taskId : undefined));
  const today = () => localDay(new Date());
  const capabilities = useTimeTracking();
  const timer = capabilities.runningTimer;
  const timerActions = createTimerActions(capabilities);
  const timingThis = () => timer.timer()?.taskId === props.taskId;
  const planning = createTaskPlanning(() =>
    props.planning ? props.taskId : undefined
  );
  const planned = () => (props.planning ? planning.sessions() : []);
  let anchor: HTMLButtonElement | undefined;

  const log = (values: TimeEntryValues) =>
    reportWrite(time.log(values), t('timeTracking.saveFailed'));
  const logLength = (minutes: number, day: string) =>
    log({ date: day, minutes, note: null, startedAt: null, endedAt: null });

  const actions = (entry: TimeEntryFieldsFragment) => (
    <Show when={entry.canEdit}>
      <Dropdown placement="bottom-end">
        <Dropdown.Trigger
          variant="ghost"
          size="icon-sm"
          class="shrink-0"
          aria-label={t('timeTracking.entryActions')}
        >
          <DotsThreeIcon class="size-4" />
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-40">
          <Dropdown.Item onSelect={() => setMode({ kind: 'edit', entry })}>
            {t('timeTracking.editEntry')}
          </Dropdown.Item>
          <Dropdown.Item
            onSelect={() =>
              reportWrite(time.remove(entry), t('timeTracking.deleteFailed'))
            }
          >
            {t('timeTracking.deleteEntry')}
          </Dropdown.Item>
        </Dropdown.Content>
      </Dropdown>
    </Show>
  );

  const plannedActions = (session: PlannedSession) => (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        class="shrink-0"
        aria-label={t('timeTracking.plannedActions')}
      >
        <DotsThreeIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-40">
        <Show when={hasStarted(session, new Date())}>
          <Dropdown.Item
            onSelect={() =>
              reportWrite(
                planning.log(session),
                t('timeTracking.logPlannedFailed')
              )
            }
          >
            {t('timeTracking.logPlanned')}
          </Dropdown.Item>
        </Show>
        <Dropdown.Item
          onSelect={() =>
            reportWrite(
              planning.remove(session),
              t('timeTracking.removePlannedFailed')
            )
          }
        >
          {t('timeTracking.removePlanned')}
        </Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  );

  return (
    <>
      <TimePill
        ref={(element) => {
          anchor = element;
        }}
        minutes={props.minutes}
        next={props.planning ? planning.next() : undefined}
        aria-expanded={open()}
        onClick={() => {
          setMode({ kind: 'list' });
          setOpened(true);
          setOpen(true);
        }}
      />
      <Popover
        open={open()}
        onOpenChange={setOpen}
        anchorRef={() => anchor}
        placement="bottom-start"
        gutter={6}
        fitViewport
      >
        <Popover.Portal>
          <Popover.Content
            aria-label={t('timeTracking.popoverTitle')}
            class="menu-surface z-modal flex max-h-[min(560px,calc(100dvh-24px))] w-80 flex-col gap-1 overflow-y-auto p-1 outline-none"
          >
            <Popover.Title class="sr-only">
              {t('timeTracking.popoverTitle')}
            </Popover.Title>
            <Switch>
              <Match
                when={(() => {
                  const current = mode();
                  return current.kind === 'edit' ? current.entry : undefined;
                })()}
              >
                {(entry) => (
                  <EntryForm
                    initial={entry()}
                    submitLabel={t('timeTracking.save')}
                    onCancel={() => setMode({ kind: 'list' })}
                    onSubmit={(values) => {
                      const edited = entry();
                      setMode({ kind: 'list' });
                      reportWrite(
                        time.update(edited, values),
                        t('timeTracking.saveFailed')
                      );
                    }}
                  />
                )}
              </Match>
              <Match
                when={(() => {
                  const current = mode();
                  return current.kind === 'new' ? current : undefined;
                })()}
              >
                {(entry) => (
                  <EntryForm
                    initial={{ minutes: entry().minutes, date: today() }}
                    submitLabel={t('timeTracking.logTime')}
                    onCancel={() => setMode({ kind: 'list' })}
                    onSubmit={(values) => {
                      setMode({ kind: 'list' });
                      log(values);
                    }}
                  />
                )}
              </Match>
              <Match when={mode().kind === 'list'}>
                <Show when={props.canEdit}>
                  <PanelLogInput
                    today={today()}
                    planning={props.planning}
                    onLog={logLength}
                    onCustom={(minutes) => setMode({ kind: 'new', minutes })}
                    onPlan={(option) =>
                      reportWrite(
                        planning.plan(option),
                        t('timeTracking.planFailed')
                      )
                    }
                  />
                  <TimerControl
                    variant="row"
                    running={timingThis()}
                    seconds={timer.seconds()}
                    disabled={
                      timer.busy() ||
                      timer.offline() ||
                      (!timingThis() && timer.pending())
                    }
                    disabledReason={
                      timer.offline()
                        ? t('timeTracking.timerOffline')
                        : undefined
                    }
                    onStart={() => timerActions.start(props.taskId)}
                    onStop={timerActions.stop}
                  />
                  <QuickLengths
                    onLog={(minutes) => logLength(minutes, today())}
                  />
                  <button
                    type="button"
                    onClick={() => setMode({ kind: 'new' })}
                    class="flex w-full items-center justify-between gap-3 rounded-md px-2 py-1.5 text-left text-sm text-ink not-touch:hover:bg-hover"
                  >
                    <span>{t('timeTracking.customEntry')}</span>
                    <span class="text-xs text-ink-muted">
                      {t('timeTracking.customEntryHint')}
                    </span>
                  </button>
                  <div class="my-1 border-t border-edge-divider" />
                </Show>
                <Show when={planned().length > 0}>
                  <PlannedList
                    sessions={planned()}
                    today={today()}
                    viewerId={capabilities.viewerId() ?? ''}
                    person={props.person}
                    actions={plannedActions}
                  />
                  <div class="my-1 border-t border-edge-divider" />
                </Show>
                <EntriesSection
                  time={time}
                  today={today()}
                  person={props.person}
                  actions={actions}
                />
              </Match>
            </Switch>
          </Popover.Content>
        </Popover.Portal>
      </Popover>
    </>
  );
}
