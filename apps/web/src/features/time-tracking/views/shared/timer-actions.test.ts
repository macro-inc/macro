import type { TimeEntryFieldsFragment } from '@service-storage/graphql/generated/graphql';
import { createClient, type Exchange, makeResult } from '@urql/core';
import { getOperationAST } from 'graphql';
import { err, ok } from 'neverthrow';
import { beforeEach, expect, it, vi } from 'vitest';
import { filter, map, pipe } from 'wonka';
import type { RunningTimerState } from '../../primitives/running-timer';
import type { RunningTimer } from '../../queries/timer';
import { createTimerActions } from './timer-actions';

const mocks = vi.hoisted(() => ({
  success: vi.fn(),
  failure: vi.fn(),
  alert: vi.fn(),
  dismiss: vi.fn(),
  remove: vi.fn(),
  choice: undefined as unknown,
  dialogNames: [] as unknown[],
  shown: [] as string[],
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: {
    success: mocks.success,
    failure: mocks.failure,
    alert: mocks.alert,
    dismiss: mocks.dismiss,
  },
}));
vi.mock('../../primitives/create-task-time', () => ({
  createTimeEntryWrites: () => ({ update: vi.fn(), remove: mocks.remove }),
}));
vi.mock('@ui/components/ImperativeDialog', () => ({
  openDialog: (
    component: { name: string },
    props: { onChoose?: (choice: unknown) => void; taskName?: string }
  ) => {
    mocks.shown.push(`open ${component.name}`);
    mocks.dialogNames.push(props.taskName);
    let resolveClosed: (event: { reason: string }) => void = () => undefined;
    const closed = new Promise<{ reason: string }>((resolve) => {
      resolveClosed = resolve;
    });
    queueMicrotask(() => props.onChoose?.(mocks.choice));
    return {
      close: () => resolveClosed({ reason: 'programmatic' }),
      closed,
    };
  },
}));

const DESIGN: RunningTimer = {
  id: 'timer-1',
  taskId: 'task-a',
  startedAt: '2026-11-23T09:00:00.000Z',
  plannedSessionId: null,
  task: {
    __typename: 'GraphqlSoupDocument',
    id: 'task-a',
    name: 'Design audit',
  },
};
const WIREFRAMES: RunningTimer = {
  id: 'timer-2',
  taskId: 'task-b',
  startedAt: '2026-11-23T10:12:00.000Z',
  plannedSessionId: null,
  task: { __typename: 'GraphqlSoupDocument', id: 'task-b', name: 'Wireframes' },
};
const SAVED: TimeEntryFieldsFragment = {
  id: 'timer-1',
  taskId: 'task-a',
  userId: 'macro|author@example.com',
  date: '2026-11-23',
  minutes: 72,
  note: null,
  startedAt: DESIGN.startedAt,
  endedAt: WIREFRAMES.startedAt,
  source: 'TIMER',
  createdAt: WIREFRAMES.startedAt,
  updatedAt: WIREFRAMES.startedAt,
  canEdit: true,
};

const calls: string[] = [];
const TOAST_ID = 7;

function fakeTimer(running: RunningTimer | undefined) {
  const timer = {
    timer: () => running,
    seconds: () => 0,
    now: () => Date.parse('2026-11-23T20:00:00.000Z'),
    pending: () => false,
    busy: () => false,
    offline: () => false,
    start: vi.fn(),
    stop: vi.fn(),
    discard: vi.fn(),
    exclusive: vi.fn(),
  } satisfies RunningTimerState;
  timer.exclusive.mockImplementation((run) =>
    run({ start: timer.start, stop: timer.stop, discard: timer.discard })
  );
  return timer;
}

/** Every planned session removal the server is asked for. */
const removedSessions: unknown[] = [];
const sessionServer: Exchange = () => (operations$) =>
  pipe(
    operations$,
    filter((operation) => operation.kind === 'mutation'),
    map((operation) => {
      const name = getOperationAST(operation.query)?.name?.value;
      if (name === 'DeletePlannedSession') {
        removedSessions.push(operation.variables?.input);
      }
      return makeResult(operation, {
        data: { deletePlannedSession: { deletedSessionId: 'removed' } },
      });
    })
  );
const SESSION_CLIENT = createClient({
  url: 'http://localhost/graphql',
  exchanges: [sessionServer],
});

function actionsFor(runningTimer: RunningTimerState) {
  return createTimerActions({
    client: () => SESSION_CLIENT,
    cacheHost: () => undefined,
    viewerId: () => SAVED.userId,
    runningTimer,
  });
}

beforeEach(() => {
  calls.length = 0;
  removedSessions.length = 0;
  mocks.dialogNames.length = 0;
  mocks.shown.length = 0;
  for (const mock of [
    mocks.success,
    mocks.failure,
    mocks.alert,
    mocks.dismiss,
    mocks.remove,
  ])
    mock.mockReset();
  mocks.success.mockReturnValue(TOAST_ID);
  mocks.dismiss.mockImplementation((id: number) =>
    mocks.shown.push(`dismiss ${id}`)
  );
  mocks.remove.mockImplementation(async () => {
    calls.push('remove');
    return ok({ kind: 'queued' });
  });
});

it('says what a switch saved, and Undo puts the first timer back', async () => {
  const timer = fakeTimer(DESIGN);
  timer.start.mockImplementation(async (args) => {
    calls.push(`start ${args.taskId} ${args.startedAt ?? ''}`.trim());
    return ok({
      kind: 'committed',
      data: {
        timeTracking: {
          id: 'tracking',
          serverNow: WIREFRAMES.startedAt,
          runningTimer: WIREFRAMES,
        },
        stoppedEntry: SAVED,
        stoppedTask: null,
        stoppedReplacedSession: null,
      },
    });
  });
  timer.discard.mockImplementation(async (timerId) => {
    calls.push(`discard ${timerId}`);
    return ok({ kind: 'committed', data: null });
  });

  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  const [message, options] = mocks.success.mock.calls[0] ?? [];
  expect(message).toBe(
    'Stopped the timer on Design audit and logged 1h 12m. Now timing Wireframes.'
  );

  calls.length = 0;
  options.actions[0].onClick();
  expect(mocks.dismiss).toHaveBeenCalledWith(TOAST_ID);
  await vi.waitFor(() => expect(calls).toHaveLength(3));
  expect(calls).toEqual([
    'discard timer-2',
    `start task-a ${DESIGN.startedAt}`,
    'remove',
  ]);
});

const REPLACED = {
  sessionId: 'session-1',
  startsAt: '2026-11-23T09:00:00.000Z',
  endsAt: '2026-11-23T10:00:00.000Z',
};

function switchedFromSession(timer: ReturnType<typeof fakeTimer>) {
  timer.start.mockImplementationOnce(async () =>
    ok({
      kind: 'committed',
      data: {
        timeTracking: {
          id: 'tracking',
          serverNow: WIREFRAMES.startedAt,
          runningTimer: WIREFRAMES,
        },
        stoppedEntry: SAVED,
        stoppedTask: null,
        stoppedReplacedSession: REPLACED,
      },
    })
  );
  timer.discard.mockImplementation(async (timerId) => {
    calls.push(`discard ${timerId}`);
    return ok({ kind: 'committed', data: null });
  });
}

function restartedReply() {
  return ok({
    kind: 'committed' as const,
    data: {
      timeTracking: {
        id: 'tracking',
        serverNow: '',
        runningTimer: { ...DESIGN, id: 'timer-3' },
      },
      stoppedEntry: null,
      stoppedTask: null,
      stoppedReplacedSession: null,
    },
  });
}

async function pressUndo() {
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  calls.length = 0;
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
}

it('Undo on a switch from a planned block plans that block again', async () => {
  const timer = fakeTimer(DESIGN);
  switchedFromSession(timer);
  timer.start.mockImplementation(async (args) => {
    calls.push(`start ${args.taskId} from ${args.restoreSession?.sessionId}`);
    return restartedReply();
  });

  actionsFor(timer).start('task-b');
  await pressUndo();

  await vi.waitFor(() => expect(calls).toHaveLength(3));
  expect(calls).toEqual([
    'discard timer-2',
    'start task-a from session-1',
    'remove',
  ]);
  expect(timer.start.mock.calls[1]?.[0]).toMatchObject({
    startedAt: DESIGN.startedAt,
    restoreSession: REPLACED,
  });
  expect(mocks.failure).not.toHaveBeenCalled();
});

it('Undo restarts the timer alone when the server cannot plan the block again', async () => {
  const timer = fakeTimer(DESIGN);
  switchedFromSession(timer);
  timer.start
    .mockImplementationOnce(async (args) => {
      calls.push(`start ${args.taskId} from ${args.restoreSession?.sessionId}`);
      return err({
        kind: 'refused',
        code: undefined,
        message:
          'Invalid value for argument "input", unknown field "restoreSession" of type "StartTimerInput"',
      });
    })
    .mockImplementationOnce(async (args) => {
      calls.push(`start ${args.taskId} from ${args.restoreSession?.sessionId}`);
      return restartedReply();
    });

  actionsFor(timer).start('task-b');
  await pressUndo();

  await vi.waitFor(() => expect(calls).toHaveLength(4));
  expect(calls).toEqual([
    'discard timer-2',
    'start task-a from session-1',
    'start task-a from undefined',
    'remove',
  ]);
  expect(timer.start.mock.calls[2]?.[0].id).toBe(
    timer.start.mock.calls[1]?.[0].id
  );
  expect(mocks.failure).not.toHaveBeenCalled();
});

it('leaves one record of the time when Undo cannot delete the saved entry', async () => {
  const timer = fakeTimer(DESIGN);
  const restarted = { ...DESIGN, id: 'timer-3' };
  timer.start
    .mockResolvedValueOnce(
      ok({
        kind: 'committed',
        data: {
          timeTracking: {
            id: 'tracking',
            serverNow: '',
            runningTimer: WIREFRAMES,
          },
          stoppedEntry: SAVED,
          stoppedTask: null,
          stoppedReplacedSession: null,
        },
      })
    )
    .mockResolvedValueOnce(
      ok({
        kind: 'committed',
        data: {
          timeTracking: {
            id: 'tracking',
            serverNow: '',
            runningTimer: restarted,
          },
          stoppedEntry: null,
          stoppedTask: null,
          stoppedReplacedSession: null,
        },
      })
    );
  timer.discard.mockResolvedValue(ok({ kind: 'committed', data: null }));
  mocks.remove.mockResolvedValue(
    err({ kind: 'failed', error: new Error('server error') })
  );
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
  await vi.waitFor(() =>
    expect(mocks.failure).toHaveBeenCalledWith(
      'Could not undo. Check the time logged on both tasks.'
    )
  );
  const restartId = timer.start.mock.calls[1]?.[0].id;
  expect(restartId).toEqual(expect.any(String));
  expect(timer.discard.mock.calls).toEqual([['timer-2'], [restartId]]);
  expect(removedSessions).toEqual([]);
});

it('removes the block it planned again when Undo cannot delete the saved entry', async () => {
  const timer = fakeTimer(DESIGN);
  switchedFromSession(timer);
  timer.start.mockImplementation(async (args) => {
    calls.push(`start ${args.taskId} from ${args.restoreSession?.sessionId}`);
    return restartedReply();
  });
  mocks.remove.mockImplementation(async () => {
    calls.push('remove');
    return err({ kind: 'failed', error: new Error('server error') });
  });

  actionsFor(timer).start('task-b');
  await pressUndo();

  await vi.waitFor(() => expect(removedSessions).toHaveLength(1));
  const restartId = timer.start.mock.calls[1]?.[0].id;
  expect(calls).toEqual([
    'discard timer-2',
    'start task-a from session-1',
    'remove',
    `discard ${restartId}`,
  ]);
  expect(removedSessions).toEqual([{ id: 'session-1', taskId: 'task-a' }]);
  expect(mocks.failure).toHaveBeenCalledWith(
    'Could not undo. Check the time logged on both tasks.'
  );
});

it('finishes Undo when a step whose reply was lost did land', async () => {
  const timer = fakeTimer(DESIGN);
  timer.start
    .mockResolvedValueOnce(
      ok({
        kind: 'committed',
        data: {
          timeTracking: {
            id: 'tracking',
            serverNow: '',
            runningTimer: WIREFRAMES,
          },
          stoppedEntry: SAVED,
          stoppedTask: null,
          stoppedReplacedSession: null,
        },
      })
    )
    .mockResolvedValueOnce(ok({ kind: 'committed', data: undefined }));
  timer.discard.mockResolvedValue(ok({ kind: 'committed', data: null }));
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
  await vi.waitFor(() => expect(mocks.remove).toHaveBeenCalledOnce());
  expect(mocks.failure).not.toHaveBeenCalled();
});

it('discards a restart whose reply was lost when Undo cannot delete the entry', async () => {
  const timer = fakeTimer(DESIGN);
  timer.start
    .mockResolvedValueOnce(
      ok({
        kind: 'committed',
        data: {
          timeTracking: {
            id: 'tracking',
            serverNow: '',
            runningTimer: WIREFRAMES,
          },
          stoppedEntry: SAVED,
          stoppedTask: null,
          stoppedReplacedSession: null,
        },
      })
    )
    .mockResolvedValueOnce(ok({ kind: 'committed', data: undefined }));
  timer.discard.mockResolvedValue(ok({ kind: 'committed', data: null }));
  mocks.remove.mockResolvedValue(
    err({ kind: 'failed', error: new Error('server error') })
  );
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
  await vi.waitFor(() =>
    expect(mocks.failure).toHaveBeenCalledWith(
      'Could not undo. Check the time logged on both tasks.'
    )
  );
  const restartId = timer.start.mock.calls[1]?.[0].id;
  expect(restartId).toEqual(expect.any(String));
  expect(timer.discard.mock.calls).toEqual([['timer-2'], [restartId]]);
});

it('keeps the saved entry when Undo cannot start the first timer again', async () => {
  const timer = fakeTimer(DESIGN);
  timer.start
    .mockResolvedValueOnce(
      ok({
        kind: 'committed',
        data: {
          timeTracking: {
            id: 'tracking',
            serverNow: '',
            runningTimer: WIREFRAMES,
          },
          stoppedEntry: SAVED,
          stoppedTask: null,
          stoppedReplacedSession: null,
        },
      })
    )
    .mockResolvedValueOnce(
      err({ kind: 'refused', code: 'OFFLINE', message: 'offline' })
    );
  timer.discard.mockResolvedValue(ok({ kind: 'committed', data: null }));
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
  await vi.waitFor(() =>
    expect(mocks.failure).toHaveBeenCalledWith(
      'Could not undo. Check the time logged on both tasks.'
    )
  );
  expect(mocks.remove).not.toHaveBeenCalled();
});

it('says nothing when Undo is pressed while another timer change runs', async () => {
  const timer = fakeTimer(DESIGN);
  timer.start.mockResolvedValueOnce(
    ok({
      kind: 'committed',
      data: {
        timeTracking: {
          id: 'tracking',
          serverNow: '',
          runningTimer: WIREFRAMES,
        },
        stoppedEntry: SAVED,
        stoppedTask: null,
        stoppedReplacedSession: null,
      },
    })
  );
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  timer.exclusive.mockResolvedValueOnce(
    err({ kind: 'refused', code: 'BUSY', message: 'busy' })
  );
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
  await vi.waitFor(() => expect(timer.exclusive).toHaveBeenCalledTimes(1));
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(mocks.failure).not.toHaveBeenCalled();
  expect(timer.discard).not.toHaveBeenCalled();
});

it('names and undoes only the timer the server says it stopped', async () => {
  const timer = fakeTimer({ ...DESIGN, id: 'timer-seen-here' });
  timer.start.mockResolvedValue(
    ok({
      kind: 'committed',
      data: {
        timeTracking: {
          id: 'tracking',
          serverNow: '',
          runningTimer: WIREFRAMES,
        },
        stoppedEntry: SAVED,
        stoppedTask: null,
        stoppedReplacedSession: null,
      },
    })
  );
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  expect(mocks.success.mock.calls[0]?.[0]).toBe(
    'Stopped the timer on Your running timer and logged 1h 12m. Now timing Wireframes.'
  );
});

it('resolves a timer past the limit even before this device has read it', async () => {
  const timer = fakeTimer(undefined);
  timer.start
    .mockResolvedValueOnce(
      err({
        kind: 'over-limit',
        timer: {
          id: DESIGN.id,
          taskId: DESIGN.taskId,
          startedAt: DESIGN.startedAt,
        },
      })
    )
    .mockResolvedValueOnce(ok({ kind: 'committed', data: undefined }));
  timer.discard.mockResolvedValue(ok({ kind: 'committed', data: null }));
  mocks.choice = { kind: 'discard' };
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(timer.start).toHaveBeenCalledTimes(2));
  expect(timer.discard).toHaveBeenCalledWith(DESIGN.id);
});

it('says nothing about a press while another timer change runs', async () => {
  const timer = fakeTimer(undefined);
  timer.start.mockResolvedValue(
    err({ kind: 'refused', code: 'BUSY', message: 'busy' })
  );
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(timer.start).toHaveBeenCalledOnce());
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(mocks.failure).not.toHaveBeenCalled();
});

it('confirms a stop with the length and an Edit action', async () => {
  const timer = fakeTimer(DESIGN);
  timer.stop.mockResolvedValue(
    ok({
      kind: 'committed',
      data: {
        timeTracking: { id: 'tracking', serverNow: '', runningTimer: null },
        entry: SAVED,
        task: null,
      },
    })
  );
  actionsFor(timer).stop();
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  const [message, options] = mocks.success.mock.calls[0] ?? [];
  expect(message).toBe('Logged 1h 12m');
  expect(options.actions[0].label).toBe('Edit');
});

it('closes the logged toast before Edit opens the entry, so it covers nothing', async () => {
  const timer = fakeTimer(DESIGN);
  timer.stop.mockResolvedValue(
    ok({
      kind: 'committed',
      data: {
        timeTracking: { id: 'tracking', serverNow: '', runningTimer: null },
        entry: SAVED,
        task: null,
      },
    })
  );
  actionsFor(timer).stop();
  await vi.waitFor(() => expect(mocks.success).toHaveBeenCalledOnce());
  mocks.success.mock.calls[0]?.[1].actions[0].onClick();
  expect(mocks.shown).toEqual([`dismiss ${TOAST_ID}`, 'open EditEntryDialog']);
});

function stoppedWithoutEntry(ranSeconds: number) {
  const timer = { ...fakeTimer(DESIGN), seconds: () => ranSeconds };
  timer.stop.mockResolvedValue(
    ok({
      kind: 'committed',
      data: {
        timeTracking: { id: 'tracking', serverNow: '', runningTimer: null },
        entry: null,
        task: null,
      },
    })
  );
  return timer;
}

it('says plainly that a stop under half a minute logged nothing', async () => {
  actionsFor(stoppedWithoutEntry(29)).stop();

  await vi.waitFor(() => expect(mocks.alert).toHaveBeenCalledOnce());
  expect(mocks.alert).toHaveBeenCalledWith('Nothing logged: under 30s');
  expect(mocks.success).not.toHaveBeenCalled();
});

it('says the timer was already discarded when a longer run saved nothing', async () => {
  actionsFor(stoppedWithoutEntry(300)).stop();

  await vi.waitFor(() => expect(mocks.alert).toHaveBeenCalledOnce());
  expect(mocks.alert).toHaveBeenCalledWith('This timer was already discarded');
  expect(mocks.success).not.toHaveBeenCalled();
});

it('asks what to log for a timer past the limit, then stops it that way', async () => {
  const timer = fakeTimer(DESIGN);
  timer.stop
    .mockResolvedValueOnce(
      err({
        kind: 'over-limit',
        timer: {
          id: DESIGN.id,
          taskId: DESIGN.taskId,
          startedAt: DESIGN.startedAt,
        },
      })
    )
    .mockResolvedValueOnce(
      ok({
        kind: 'committed',
        data: {
          timeTracking: { id: 'tracking', serverNow: '', runningTimer: null },
          entry: SAVED,
          task: null,
        },
      })
    );
  mocks.choice = { kind: 'log-all' };
  actionsFor(timer).stop();
  await vi.waitFor(() => expect(timer.stop).toHaveBeenCalledTimes(2));
  expect(timer.stop).toHaveBeenLastCalledWith({
    timerId: DESIGN.id,
    logAll: true,
  });
  await vi.waitFor(() =>
    expect(mocks.success).toHaveBeenCalledWith(
      'Logged 1h 12m',
      expect.anything()
    )
  );
});

it('names the stopped task when a start logs a timer past the limit', async () => {
  const timer = fakeTimer(DESIGN);
  timer.start
    .mockResolvedValueOnce(
      err({
        kind: 'over-limit',
        timer: {
          id: DESIGN.id,
          taskId: DESIGN.taskId,
          startedAt: DESIGN.startedAt,
        },
      })
    )
    .mockResolvedValueOnce(ok({ kind: 'committed', data: undefined }));
  timer.stop.mockResolvedValue(
    ok({
      kind: 'committed',
      data: {
        timeTracking: { id: 'tracking', serverNow: '', runningTimer: null },
        entry: SAVED,
        task: null,
      },
    })
  );
  mocks.choice = { kind: 'log-all' };
  actionsFor(timer).start('task-b');
  await vi.waitFor(() => expect(timer.start).toHaveBeenCalledTimes(2));
  expect(mocks.dialogNames).toEqual(['Design audit']);
  expect(mocks.success).toHaveBeenCalledWith(
    'Logged 1h 12m on Design audit',
    expect.anything()
  );
});

it('says why a timer cannot change offline', async () => {
  const timer = fakeTimer(undefined);
  timer.start.mockResolvedValue(
    err({ kind: 'refused', code: 'OFFLINE', message: 'offline' })
  );
  actionsFor(timer).start('task-b');
  await vi.waitFor(() =>
    expect(mocks.failure).toHaveBeenCalledWith('The timer needs a connection')
  );
});
