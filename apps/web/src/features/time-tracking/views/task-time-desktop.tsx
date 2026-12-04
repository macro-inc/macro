import { t } from '@app/lib/i18n';
import { createNaturalTime } from '@core/natural-time/create-natural-time';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { Popover } from '@kobalte/core/popover';
import type { TimeEntryFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { Dropdown } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  onCleanup,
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
import { planChoicesFor } from '../primitives/create-plan-options';
import { createTaskPlanning } from '../primitives/create-task-planning';
import { createTaskTime } from '../primitives/create-task-time';
import { EntriesSection } from './shared/entries-section';
import { PlannedActions } from './shared/planned-actions';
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
  // The panel keeps the place it opened at while it is open. What the pill
  // shows changes with each plan and entry, and a narrower or wider pill can
  // rewrap the property row, carrying a panel that follows it away from the
  // pointer. The place is held relative to the row, so it scrolls with it.
  // A row that changes width (a resized window, a toggled sidebar) rewraps
  // every property and leaves no such place, so the pill's place is taken
  // again.
  let held:
    | { x: number; y: number; width: number; height: number; row: number }
    | undefined;
  const hold = () => {
    const row = anchor?.parentElement;
    if (!anchor || !row) return undefined;
    const pill = anchor.getBoundingClientRect();
    const at = row.getBoundingClientRect();
    return {
      x: pill.x - at.x,
      y: pill.y - at.y,
      width: pill.width,
      height: pill.height,
      row: at.width,
    };
  };
  const resized = (width: number) =>
    held !== undefined && Math.abs(width - held.row) > 0.5;
  const openPanel = (next: boolean) => {
    held = next ? hold() : undefined;
    setOpen(next);
  };
  // A row can change width without moving the pill, which places nothing
  // again; its place is taken then, before a later rewrap reads as a resize.
  createEffect(() => {
    const row = open() ? anchor?.parentElement : undefined;
    if (!row) return;
    const observer = new ResizeObserver(() => {
      if (resized(row.getBoundingClientRect().width)) held = hold();
    });
    observer.observe(row);
    onCleanup(() => observer.disconnect());
  });
  const heldRect = (pill?: HTMLElement) => {
    const row = pill?.parentElement;
    if (!held || !row) return undefined;
    const at = row.getBoundingClientRect();
    if (resized(at.width)) held = hold();
    if (!held) return undefined;
    return {
      x: at.x + held.x,
      y: at.y + held.y,
      width: held.width,
      height: held.height,
    };
  };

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
          openPanel(true);
        }}
      />
      <Popover
        open={open()}
        onOpenChange={openPanel}
        anchorRef={() => anchor}
        getAnchorRect={heldRect}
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
                    actions={(session) => (
                      <PlannedActions
                        session={session}
                        planning={planning}
                        canEdit={props.canEdit}
                      />
                    )}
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
