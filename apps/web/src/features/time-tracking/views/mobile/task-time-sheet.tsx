import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import {
  SwipableRow,
  SwipableRowProvider,
} from '@app/components/app/mobile/SwipableRow';
import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import PencilIcon from '@icon/system/regular/pencil-line.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import type { TimeEntryFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { createSignal, type JSX, Match, Show, Switch } from 'solid-js';
import { EntryForm } from '../../components/entry-form';
import { QuickLengths } from '../../components/log-time-input';
import { PlannedList } from '../../components/planned-list';
import { TimePill } from '../../components/time-pill';
import { TimerControl } from '../../components/timer-control';
import { useTimeTracking } from '../../context/time-tracking-context';
import { localDay } from '../../core/entry-days';
import { hasStarted } from '../../core/planned-days';
import { createTaskPlanning } from '../../primitives/create-task-planning';
import { createTaskTime } from '../../primitives/create-task-time';
import { EntriesSection } from '../shared/entries-section';
import { PlannedActions } from '../shared/planned-actions';
import { reportWrite } from '../shared/report-write';
import type { TaskTimeViewProps } from '../shared/task-time-props';
import { createTimerActions } from '../shared/timer-actions';
import { PlanTimePage } from './plan-time-page';

type Mode =
  | { kind: 'list' }
  | { kind: 'new' }
  | { kind: 'plan' }
  | { kind: 'edit'; entry: TimeEntryFieldsFragment };

/**
 * One's own entry, which a tap anywhere on opens for editing. The button lies
 * over the row rather than around it, so the note's Show more stays a button
 * of its own.
 */
function EditableEntry(props: {
  onEdit: () => void;
  children: JSX.Element;
}): JSX.Element {
  return (
    <div class="relative w-full">
      {props.children}
      <button
        type="button"
        class="absolute inset-0"
        aria-label={t('timeTracking.editEntry')}
        onClick={() => props.onEdit()}
      />
    </div>
  );
}

/**
 * The Time pill and its bottom sheet, on touch devices. Given `open`, the
 * sheet opens for whoever holds it (My week's Log time) and the pill stays
 * out.
 */
export function TaskTimeSheet(
  props: TaskTimeViewProps & {
    open?: boolean;
    onOpenChange?(open: boolean): void;
  }
): JSX.Element {
  const [ownOpen, setOwnOpen] = createSignal(false);
  const controlled = () => props.open !== undefined;
  const open = () => props.open ?? ownOpen();
  const setOpen = (next: boolean) => {
    if (props.onOpenChange) props.onOpenChange(next);
    else setOwnOpen(next);
  };
  const [mode, setMode] = createSignal<Mode>({ kind: 'list' });
  const [list, setList] = createSignal<HTMLElement>();
  // Entries load when the panel first opens; the pill reads the total from
  // the task.
  const [opened, setOpened] = createSignal(false);
  const time = createTaskTime(() =>
    opened() || (controlled() && open()) ? props.taskId : undefined
  );
  const today = () => localDay(new Date());
  const capabilities = useTimeTracking();
  const timer = capabilities.runningTimer;
  const timerActions = createTimerActions(capabilities);
  const timingThis = () => timer.timer()?.taskId === props.taskId;
  const own = (id: string) =>
    time.entries().find((entry) => entry.id === id && entry.canEdit);
  const planning = createTaskPlanning(() =>
    props.planning ? props.taskId : undefined
  );
  const planned = () => (props.planning ? planning.sessions() : []);
  const plannedSession = (id: string) =>
    planned().find((session) => session.id === id);
  const [plannedRows, setPlannedRows] = createSignal<HTMLElement>();
  const editing = () => {
    const current = mode();
    return current.kind === 'edit' ? current.entry : undefined;
  };
  // Close as the title menu's timer row does: a tap outside an open sheet
  // only closes it, so the toast that follows would need a second tap.
  const thenClose = (action: () => void) => () => {
    action();
    setOpen(false);
  };

  return (
    <>
      <Show when={!controlled()}>
        <TimePill
          minutes={props.minutes}
          next={props.planning ? planning.next() : undefined}
          aria-expanded={open()}
          class="min-h-9"
          onClick={() => {
            setMode({ kind: 'list' });
            setOpened(true);
            setOpen(true);
          }}
        />
      </Show>
      <MobileDrawer side="bottom" open={open()} onOpenChange={setOpen}>
        <MobileDrawer.Portal>
          <MobileDrawer.Overlay />
          <MobileDrawer.Content maxHeight={90}>
            <MobileDrawer.Handle />
            <MobileDrawer.Title class="px-4 pb-2 text-base font-medium text-ink">
              {t('timeTracking.popoverTitle')}
            </MobileDrawer.Title>
            <MobileDrawer.ScrollBody class="flex flex-col gap-2 px-2 pb-4">
              <Switch>
                <Match when={editing()}>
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
                      onDelete={() => {
                        const deleted = entry();
                        setMode({ kind: 'list' });
                        reportWrite(
                          time.remove(deleted),
                          t('timeTracking.deleteFailed')
                        );
                      }}
                    />
                  )}
                </Match>
                <Match when={mode().kind === 'plan'}>
                  <PlanTimePage
                    onBack={() => setMode({ kind: 'list' })}
                    onPlan={(span) =>
                      reportWrite(
                        planning.plan(span),
                        t('timeTracking.planFailed')
                      )
                    }
                  />
                </Match>
                <Match when={mode().kind === 'new'}>
                  <EntryForm
                    initial={{ date: today() }}
                    submitLabel={t('timeTracking.logTime')}
                    onCancel={() => setMode({ kind: 'list' })}
                    onSubmit={(values) => {
                      setMode({ kind: 'list' });
                      reportWrite(
                        time.log(values),
                        t('timeTracking.saveFailed')
                      );
                    }}
                  />
                </Match>
                <Match when={mode().kind === 'list'}>
                  <Show when={props.canEdit}>
                    <TimerControl
                      variant="block"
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
                      onStart={thenClose(() =>
                        timerActions.start(props.taskId)
                      )}
                      onStop={thenClose(timerActions.stop)}
                    />
                    <QuickLengths
                      chips
                      onLog={(minutes) =>
                        reportWrite(
                          time.log({
                            date: today(),
                            minutes,
                            note: null,
                            startedAt: null,
                            endedAt: null,
                          }),
                          t('timeTracking.saveFailed')
                        )
                      }
                    />
                    <button
                      type="button"
                      onClick={() => setMode({ kind: 'new' })}
                      class="flex min-h-[44px] w-full items-center justify-between gap-3 rounded-md px-2 text-left text-sm text-ink"
                    >
                      <span>{t('timeTracking.customEntry')}</span>
                      <span class="text-xs text-ink-muted">
                        {t('timeTracking.customEntryHint')}
                      </span>
                    </button>
                    <Show when={props.planning}>
                      <button
                        type="button"
                        onClick={() => setMode({ kind: 'plan' })}
                        class="flex min-h-[44px] w-full items-center rounded-md px-2 text-left text-sm text-ink"
                      >
                        {t('timeTracking.planTimeRow')}
                      </button>
                    </Show>
                  </Show>
                  <Show when={planned().length > 0}>
                    <SwipableRowProvider
                      container={plannedRows}
                      canSwipeLeft={(id) => plannedSession(id) !== undefined}
                      canSwipeRight={(id) => {
                        const session = plannedSession(id);
                        return (
                          !!session &&
                          props.canEdit &&
                          hasStarted(session, new Date())
                        );
                      }}
                      onSwipeLeft={(id) => {
                        const session = plannedSession(id);
                        if (session) {
                          reportWrite(
                            planning.remove(session),
                            t('timeTracking.removePlannedFailed')
                          );
                        }
                      }}
                      onSwipeRight={(id) => {
                        const session = plannedSession(id);
                        if (session) {
                          reportWrite(
                            planning.log(session),
                            t('timeTracking.logPlannedFailed')
                          );
                        }
                      }}
                    >
                      <div ref={setPlannedRows} class="overflow-hidden">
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
                          row={(session, content) => (
                            <SwipableRow
                              id={session.id}
                              class="group/planned"
                              rowBgClass="bg-transparent group-data-swipe-interacting/planned:bg-menu"
                              swipeLeftColor="bg-failure"
                              swipeLeftRevealedComponent={
                                <TrashIcon
                                  class="size-6 text-surface opacity-0 group-data-swipe-interacting/planned:opacity-100"
                                  aria-label={t('timeTracking.removePlanned')}
                                />
                              }
                              swipeRightColor="bg-accent"
                              swipeRightRevealedComponent={
                                <CheckIcon
                                  class="size-6 text-surface opacity-0 group-data-swipe-interacting/planned:opacity-100"
                                  aria-label={t('timeTracking.logPlanned')}
                                />
                              }
                            >
                              {content}
                            </SwipableRow>
                          )}
                        />
                      </div>
                    </SwipableRowProvider>
                  </Show>
                  <SwipableRowProvider
                    container={list}
                    canSwipeLeft={(id) => own(id) !== undefined}
                    canSwipeRight={(id) => own(id) !== undefined}
                    onSwipeLeft={(id) => {
                      const entry = own(id);
                      if (entry) {
                        reportWrite(
                          time.remove(entry),
                          t('timeTracking.deleteFailed')
                        );
                      }
                    }}
                    onSwipeRight={(id) => {
                      const entry = own(id);
                      if (entry) setMode({ kind: 'edit', entry });
                    }}
                  >
                    <div ref={setList} class="overflow-hidden">
                      <EntriesSection
                        time={time}
                        today={today()}
                        person={props.person}
                        row={(entry, content) => (
                          <Show when={entry.canEdit} fallback={content}>
                            {/* At rest the row lets the sheet's glass through, as
                                others' rows do; only a swipe fills it, over the
                                actions it then reveals. */}
                            <SwipableRow
                              id={entry.id}
                              class="group/entry"
                              rowBgClass="bg-transparent group-data-swipe-interacting/entry:bg-menu"
                              swipeLeftColor="bg-failure"
                              swipeLeftRevealedComponent={
                                <TrashIcon
                                  class="size-6 text-surface opacity-0 group-data-swipe-interacting/entry:opacity-100"
                                  aria-label={t('timeTracking.deleteEntry')}
                                />
                              }
                              swipeRightColor="bg-accent"
                              swipeRightRevealedComponent={
                                <PencilIcon
                                  class="size-6 text-surface opacity-0 group-data-swipe-interacting/entry:opacity-100"
                                  aria-label={t('timeTracking.editEntry')}
                                />
                              }
                            >
                              <EditableEntry
                                onEdit={() => setMode({ kind: 'edit', entry })}
                              >
                                {content}
                              </EditableEntry>
                            </SwipableRow>
                          </Show>
                        )}
                      />
                    </div>
                  </SwipableRowProvider>
                </Match>
              </Switch>
            </MobileDrawer.ScrollBody>
          </MobileDrawer.Content>
        </MobileDrawer.Portal>
      </MobileDrawer>
    </>
  );
}
