import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import type { TimeEntryFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { openDialog } from '@ui/components/ImperativeDialog';
import { err } from 'neverthrow';
import { v7 as uuidv7 } from 'uuid';
import { EditEntryDialog } from '../../components/edit-entry-dialog';
import {
  type OverLimitChoice,
  OverLimitDialog,
} from '../../components/over-limit-dialog';
import type { TimeTrackingCapabilities } from '../../context/time-tracking-context';
import { formatLength } from '../../core/format-length';
import { loggedMinutes } from '../../core/timer-clock';
import { createPlannedSessionWrites } from '../../primitives/create-planned-sessions';
import { createTimeEntryWrites } from '../../primitives/create-task-time';
import {
  type ReplacedSession,
  type RunningTimer,
  refusesStartSession,
} from '../../queries/timer';
import type {
  OverLimitTimer,
  TimeWriteError,
} from '../../queries/write-result';
import { reportWrite } from './report-write';

function taskName(name: string | null | undefined): string {
  return name?.trim() || t('timeTracking.untitledTask');
}

function runningTaskName(timer: RunningTimer): string {
  return taskName(timer.task?.name);
}

/** What to say about a refused timer change; nothing for a press while another runs. */
function failureMessage(error: TimeWriteError): string | undefined {
  if (error.kind === 'refused' && error.code === 'BUSY') return undefined;
  if (error.kind === 'refused' && error.code === 'OFFLINE') {
    return t('timeTracking.timerOffline');
  }
  if (error.kind === 'refused' && error.code === 'FORBIDDEN') {
    return t('timeTracking.notAllowed');
  }
  return t('timeTracking.timerFailed');
}

function chooseOverLimit(
  timer: OverLimitTimer,
  name: string,
  nowMs: number
): Promise<OverLimitChoice | undefined> {
  let chosen: OverLimitChoice | undefined;
  const handle = openDialog(OverLimitDialog, {
    taskName: name,
    startedAt: timer.startedAt,
    nowMs,
    onChoose: (choice) => {
      chosen = choice;
      handle.close();
    },
  });
  return handle.closed.then(() => chosen);
}

/**
 * Start, stop and discard the person's timer with the design's confirmations:
 * a toast with Edit after a stop, a toast with Undo after a start that
 * stopped another timer, and the over-limit choice when the server refuses
 * to stop a timer that ran too long.
 */
export function createTimerActions(capabilities: TimeTrackingCapabilities) {
  const { runningTimer } = capabilities;
  const writes = createTimeEntryWrites(capabilities);
  const sessions = createPlannedSessionWrites(capabilities);
  const fail = (error: TimeWriteError) => {
    const message = failureMessage(error);
    if (message) toast.failure(message);
  };
  /** The running timer's task name, when it is the timer the server named. */
  const nameOf = (timerId: string, local: RunningTimer | undefined) =>
    local?.id === timerId
      ? runningTaskName(local)
      : t('timeTracking.yourRunningTimer');

  /** Name the task only when the person pressed Start on another one. */
  const showLogged = (entry: TimeEntryFieldsFragment, otherTask?: string) => {
    const length = formatLength(entry.minutes);
    const toastId = toast.success(
      otherTask
        ? t('timeTracking.loggedOn', { length, task: otherTask })
        : t('timeTracking.logged', { length }),
      {
        actionLayout: 'inline',
        actions: [
          {
            label: t('timeTracking.edit'),
            onClick: () => {
              if (toastId !== undefined) toast.dismiss(toastId);
              openDialog(EditEntryDialog, {
                entry,
                onSave: (values) =>
                  reportWrite(
                    writes.update(entry, values),
                    t('timeTracking.saveFailed')
                  ),
              });
            },
          },
        ],
      }
    );
  };

  /** Settle a timer the server refused to stop; true once it is gone. */
  async function resolveOverLimit(
    timer: OverLimitTimer,
    name: string,
    origin: 'start' | 'stop'
  ): Promise<boolean> {
    const choice = await chooseOverLimit(timer, name, runningTimer.now());
    if (!choice) return false;
    if (choice.kind === 'discard') {
      const discarded = await runningTimer.discard(timer.id);
      if (discarded.isErr()) fail(discarded.error);
      return discarded.isOk();
    }
    const stopped = await runningTimer.stop(
      choice.kind === 'log-all'
        ? { timerId: timer.id, logAll: true }
        : { timerId: timer.id, endedAt: choice.endedAt }
    );
    if (stopped.isErr()) {
      fail(stopped.error);
      return false;
    }
    const entry =
      stopped.value.kind === 'committed' ? stopped.value.data?.entry : null;
    if (entry) showLogged(entry, origin === 'start' ? name : undefined);
    return true;
  }

  /**
   * Undo a switch from what the server says it stopped: discard the new
   * timer, start the stopped one again at its own start, planning the session
   * its entry replaced again to work from, and only then delete the entry it
   * saved, so a failed step never loses the time. A server that cannot plan
   * the session again gets the timer alone. If that delete fails, the
   * restarted timer is discarded and the restored session removed again, so
   * the entry stays the one record of the interval. No other timer change
   * runs in between.
   */
  async function undoSwitch(
    stopped: TimeEntryFieldsFragment,
    replaced: ReplacedSession | undefined,
    newTimerId: string
  ) {
    const startedAt = stopped.startedAt;
    if (!startedAt) return toast.failure(t('timeTracking.undoFailed'));
    const interaction = beginInteraction('time.timer.undo_switch', {
      attributes: {
        'task.id': stopped.taskId,
        'time.restores_session': replaced !== undefined,
      },
    });
    let began = false;
    try {
      const undone = await runningTimer.exclusive(async (timerOps) => {
        began = true;
        const discarded = await timerOps.discard(newTimerId);
        if (discarded.isErr()) return err(discarded.error);
        const restartId = uuidv7();
        const restart = (restoreSession?: ReplacedSession) =>
          timerOps.start({
            id: restartId,
            taskId: stopped.taskId,
            startedAt,
            restoreSession,
          });
        const first = await restart(replaced);
        const restored = first.isOk() ? replaced : undefined;
        const restarted =
          replaced && refusesStartSession(first, 'restoreSession')
            ? await restart()
            : first;
        if (restarted.isErr()) return err(restarted.error);
        const removed = await writes.remove(stopped);
        if (removed.isOk()) return removed;
        await timerOps.discard(restartId);
        if (restored) {
          await sessions.remove(
            {
              id: restored.sessionId,
              taskId: stopped.taskId,
              startsAt: restored.startsAt,
              endsAt: restored.endsAt,
            },
            'timer.undo'
          );
        }
        return removed;
      });
      if (undone.isErr() && !began) return fail(undone.error);
      if (undone.isErr()) toast.failure(t('timeTracking.undoFailed'));
    } finally {
      interaction.end();
    }
  }

  /**
   * Start timing a task; `plannedSessionId` works from one of the person's
   * planned sessions on it, which the logged entry then replaces.
   */
  async function start(
    taskId: string,
    plannedSessionId?: string
  ): Promise<void> {
    const interaction = beginInteraction('time.timer.start', {
      attributes: {
        'task.id': taskId,
        'time.from_session': plannedSessionId !== undefined,
      },
    });
    try {
      const previous = runningTimer.timer();
      const started = await runningTimer.start({ taskId, plannedSessionId });
      if (started.isErr()) {
        if (started.error.kind === 'over-limit') {
          const resolved = await resolveOverLimit(
            started.error.timer,
            nameOf(started.error.timer.id, previous),
            'start'
          );
          if (resolved) await start(taskId, plannedSessionId);
          return;
        }
        fail(started.error);
        return;
      }
      const data =
        started.value.kind === 'committed' ? started.value.data : undefined;
      const stoppedEntry = data?.stoppedEntry;
      const replaced = data?.stoppedReplacedSession ?? undefined;
      const newTimer = data?.timeTracking.runningTimer;
      if (!stoppedEntry || !newTimer) return;
      // A saved timer entry keeps its timer's id: name the task only when it
      // is the timer this device saw running.
      const toastId = toast.success(
        t('timeTracking.switched', {
          previous: nameOf(stoppedEntry.id, previous),
          length: formatLength(stoppedEntry.minutes),
          task: runningTaskName(newTimer),
        }),
        {
          actionLayout: 'inline',
          actions: [
            {
              label: t('timeTracking.undo'),
              onClick: () => {
                if (toastId !== undefined) toast.dismiss(toastId);
                fireAndForget(
                  undoSwitch(stoppedEntry, replaced, newTimer.id),
                  'time-tracking-undo'
                );
              },
            },
          ],
        }
      );
    } finally {
      interaction.end();
    }
  }

  async function stop(): Promise<void> {
    const timer = runningTimer.timer();
    if (!timer) return;
    const ranSeconds = runningTimer.seconds();
    const interaction = beginInteraction('time.timer.stop', {
      attributes: { 'task.id': timer.taskId },
    });
    try {
      const stopped = await runningTimer.stop({ timerId: timer.id });
      if (stopped.isErr()) {
        if (stopped.error.kind === 'over-limit') {
          await resolveOverLimit(
            stopped.error.timer,
            nameOf(stopped.error.timer.id, timer),
            'stop'
          );
          return;
        }
        fail(stopped.error);
        return;
      }
      const reply =
        stopped.value.kind === 'committed' ? stopped.value.data : undefined;
      // No reply means the stop landed but its answer was lost: say nothing.
      if (reply?.entry) showLogged(reply.entry);
      else if (reply && loggedMinutes(ranSeconds) === 0)
        toast.alert(t('timeTracking.nothingLogged'));
      else if (reply) toast.alert(t('timeTracking.timerDiscarded'));
    } finally {
      interaction.end();
    }
  }

  async function discard(): Promise<void> {
    const timer = runningTimer.timer();
    if (!timer) return;
    const discarded = await runningTimer.discard(timer.id);
    if (discarded.isErr()) fail(discarded.error);
  }

  return {
    start: (taskId: string, plannedSessionId?: string) =>
      fireAndForget(start(taskId, plannedSessionId), 'time-tracking'),
    stop: () => fireAndForget(stop(), 'time-tracking'),
    discard: () => fireAndForget(discard(), 'time-tracking'),
  };
}

export type TimerActions = ReturnType<typeof createTimerActions>;
