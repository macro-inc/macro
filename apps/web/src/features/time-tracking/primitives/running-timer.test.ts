import type { Client } from '@urql/core';
import { err, ok } from 'neverthrow';
import { createMemo, createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest';
import type { TimeTrackingChange } from '../queries/time-tracking-changes';
import type { RunningTimer, ServerClockReading } from '../queries/timer';
import { createRunningTimer } from './running-timer';

const STARTED = '2026-11-23T10:00:00.000Z';
const TIMER: RunningTimer = {
  id: 'timer-1',
  taskId: 'task-1',
  startedAt: STARTED,
  plannedSessionId: null,
  task: { __typename: 'GraphqlSoupDocument', id: 'task-1', name: 'Wireframes' },
};

const query = vi.hoisted(() => ({
  refetch: vi.fn(),
  startTimer: vi.fn(),
  stopTimer: vi.fn(),
  discardTimer: vi.fn(),
  readRunningTimer: vi.fn(),
  onChange: undefined as
    | ((change: TimeTrackingChange) => Promise<unknown>)
    | undefined,
}));
const [timer, setTimer] = createSignal<RunningTimer | undefined>();
const [serverClock, setServerClock] = createSignal<ServerClockReading>();
let offline = false;

vi.mock('../queries/timer', async (importOriginal) => ({
  refusesStartSession: (
    await importOriginal<typeof import('../queries/timer')>()
  ).refusesStartSession,
  createRunningTimerQuery: () => ({
    timer,
    serverClock,
    answered: () => serverClock() !== undefined,
    refetch: query.refetch,
  }),
  startTimer: query.startTimer,
  stopTimer: query.stopTimer,
  discardTimer: query.discardTimer,
  readRunningTimer: query.readRunningTimer,
}));
vi.mock('../queries/time-tracking-changes', () => ({
  refreshOnTimeTrackingChanges: (
    onChange: (change: TimeTrackingChange) => Promise<unknown>
  ) => {
    query.onChange = onChange;
  },
}));
vi.mock('@core/util/connectivity', () => ({
  createBrowserOfflineSignal: () => () => offline,
  deviceLooksOffline: () => offline,
}));

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-11-23T10:10:00.000Z'));
  setTimer(undefined);
  setServerClock(undefined);
  offline = false;
  query.refetch.mockReset();
  query.startTimer.mockReset();
  query.stopTimer.mockReset();
  query.discardTimer.mockReset();
  query.readRunningTimer.mockReset();
  query.refetch.mockResolvedValue({ error: null });
});

afterEach(() => {
  vi.useRealTimers();
});

let dispose: (() => void) | undefined;

afterEach(() => dispose?.());

/** The timer's state, set up in a root whose effects have already run. */
function mountTimer() {
  return createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return createRunningTimer({
      client: () => ({}) as Client,
      enabled: () => true,
    });
  });
}

it('counts on the server clock taken from its reply', () => {
  const state = mountTimer();
  setTimer(TIMER);
  expect(state.seconds()).toBe(600);
  setServerClock({
    serverNow: '2026-11-23T10:10:05.000Z',
    readAt: Date.now(),
  });
  expect(state.seconds()).toBe(605);
  vi.advanceTimersByTime(2_000);
  expect(state.seconds()).toBe(607);
});

it('is pending until the server answers this page', () => {
  const state = mountTimer();
  setTimer(TIMER);
  expect(state.pending()).toBe(true);
  setServerClock({
    serverNow: '2026-11-23T10:10:00.000Z',
    readAt: Date.now(),
  });
  expect(state.pending()).toBe(false);
});

it('keeps the correction a reply gave as time passes', () => {
  const state = mountTimer();
  setTimer(TIMER);
  setServerClock({
    serverNow: '2026-11-23T10:10:05.000Z',
    readAt: Date.now(),
  });
  vi.advanceTimersByTime(5 * 60_000);
  expect(state.seconds()).toBe(905);
});

it('shows the elapsed time as soon as a hidden page shows again', () => {
  const state = mountTimer();
  setTimer(TIMER);
  const shown = createRoot((disposeShown) => {
    onTestFinished(disposeShown);
    return createMemo(() => state.seconds());
  });
  expect(shown()).toBe(600);
  // A hidden page's interval waits, while the clock keeps going.
  vi.setSystemTime(new Date('2026-11-23T10:15:00.000Z'));
  expect(shown()).toBe(600);
  document.dispatchEvent(new Event('visibilitychange'));
  expect(shown()).toBe(900);
});

it('refuses timer writes offline without asking the server', async () => {
  offline = true;
  const result = await mountTimer().start({ taskId: 'task-1' });
  expect(result.isErr() && result.error).toMatchObject({
    kind: 'refused',
    code: 'OFFLINE',
  });
  expect(query.startTimer).not.toHaveBeenCalled();
});

it('starts through the server when online', async () => {
  query.startTimer.mockResolvedValue(
    ok({ kind: 'committed', data: undefined })
  );
  const result = await mountTimer().start({ taskId: 'task-1' });
  expect(result.isOk()).toBe(true);
  expect(query.startTimer).toHaveBeenCalledWith(
    { id: expect.any(String), taskId: 'task-1' },
    expect.anything()
  );
});

it.each([
  [
    'a server that predates the field',
    undefined,
    'Invalid value for argument "input", unknown field "plannedSessionId" of type "StartTimerInput"',
  ],
  ['a session gone from the server', 'NOT_FOUND', 'planned session not found'],
])(
  'starts from a planned session, and without it on %s',
  async (_case, code, message) => {
    query.startTimer
      .mockResolvedValueOnce(err({ kind: 'refused', code, message }))
      .mockResolvedValueOnce(ok({ kind: 'committed', data: undefined }));
    const result = await mountTimer().start({
      taskId: 'task-1',
      plannedSessionId: 'session-1',
    });
    expect(result.isOk()).toBe(true);
    const [first, second] = query.startTimer.mock.calls.map(([args]) => args);
    expect(first).toMatchObject({ plannedSessionId: 'session-1' });
    expect(second).toEqual({ ...first, plannedSessionId: undefined });
  }
);

it('keeps any other refusal of a start from a session', async () => {
  query.startTimer.mockResolvedValue(
    err({ kind: 'refused', code: 'NOT_FOUND', message: 'task not found' })
  );
  const result = await mountTimer().start({
    taskId: 'task-1',
    plannedSessionId: 'session-1',
  });
  expect(result.isErr() && result.error).toMatchObject({ code: 'NOT_FOUND' });
  expect(query.startTimer).toHaveBeenCalledOnce();
});

it('refuses a second timer change while one is in flight', async () => {
  let finish: (value: unknown) => void = () => undefined;
  query.startTimer.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    })
  );
  const state = mountTimer();
  const first = state.start({ taskId: 'task-1' });
  const second = await state.start({ taskId: 'task-2' });
  expect(second.isErr() && second.error).toMatchObject({ code: 'BUSY' });
  expect(state.busy()).toBe(true);
  finish(ok({ kind: 'committed', data: undefined }));
  await first;
  expect(state.busy()).toBe(false);
  expect(query.startTimer).toHaveBeenCalledOnce();
});

it('reads the current time even while no timer runs', () => {
  const state = mountTimer();
  vi.setSystemTime(new Date('2026-11-23T11:10:00.000Z'));
  expect(state.now()).toBe(Date.parse('2026-11-23T11:10:00.000Z'));
});

const LOST = err({ kind: 'failed', error: new Error('connection closed') });

/** The timer the server runs for the start under test, under the id it was sent. */
function serverRunsTheStart() {
  query.readRunningTimer.mockImplementation(async () =>
    ok({ ...TIMER, id: query.startTimer.mock.calls[0]?.[0].id })
  );
}

it('counts a start whose reply is lost as done when the server runs it', async () => {
  query.startTimer.mockResolvedValue(LOST);
  serverRunsTheStart();
  const result = await mountTimer().start({ taskId: 'task-1' });
  expect(result.isOk() && result.value).toEqual({
    kind: 'committed',
    data: undefined,
  });
  expect(query.startTimer).toHaveBeenCalledOnce();
});

it('asks the server, not a refetch that settles before the screen catches up', async () => {
  query.startTimer.mockResolvedValue(LOST);
  query.refetch.mockResolvedValue({ error: null });
  serverRunsTheStart();
  const state = mountTimer();
  expect(state.timer()).toBeUndefined();
  const result = await state.start({ taskId: 'task-1' });
  expect(result.isOk()).toBe(true);
});

it('holds the next press until the server has answered', async () => {
  query.startTimer.mockResolvedValue(LOST);
  let answer: (value: unknown) => void = () => undefined;
  query.readRunningTimer.mockReturnValue(
    new Promise((resolve) => {
      answer = resolve;
    })
  );
  const state = mountTimer();
  const pressed = state.start({ taskId: 'task-1' });
  await vi.waitFor(() => expect(query.readRunningTimer).toHaveBeenCalledOnce());
  const again = await state.start({ taskId: 'task-1' });
  expect(again.isErr() && again.error).toMatchObject({ code: 'BUSY' });
  expect(query.startTimer).toHaveBeenCalledOnce();
  answer(ok({ ...TIMER, id: query.startTimer.mock.calls[0]?.[0].id }));
  await pressed;
  expect(state.busy()).toBe(false);
});

it('keeps the failure when the lost start did not land', async () => {
  query.startTimer.mockResolvedValue(LOST);
  query.readRunningTimer.mockResolvedValue(ok(undefined));
  const result = await mountTimer().start({ taskId: 'task-1' });
  expect(result.isErr() && result.error.kind).toBe('failed');
});

it('keeps the failure when another timer runs on that task', async () => {
  query.startTimer.mockResolvedValue(LOST);
  query.readRunningTimer.mockResolvedValue(ok(TIMER));
  const result = await mountTimer().start({ taskId: TIMER.taskId });
  expect(result.isErr() && result.error.kind).toBe('failed');
});

it('keeps the failure when the server cannot be read either', async () => {
  query.stopTimer.mockResolvedValue(LOST);
  query.readRunningTimer.mockResolvedValue(err(new Error('offline')));
  const result = await mountTimer().stop({ timerId: TIMER.id });
  expect(result.isErr() && result.error.kind).toBe('failed');
});

it.each(['stop', 'discard'] as const)(
  'counts a lost %s as done once the timer is gone from the server, even while the screen still shows it',
  async (action) => {
    setTimer(TIMER);
    query.stopTimer.mockResolvedValue(LOST);
    query.discardTimer.mockResolvedValue(LOST);
    query.readRunningTimer.mockResolvedValue(ok(undefined));
    const state = mountTimer();
    const result =
      action === 'stop'
        ? await state.stop({ timerId: TIMER.id })
        : await state.discard(TIMER.id);
    expect(result.isOk()).toBe(true);
    expect(state.timer()).toEqual(TIMER);
  }
);

it.each(['stop', 'discard'] as const)(
  'keeps the failure when a lost %s left the timer running',
  async (action) => {
    query.stopTimer.mockResolvedValue(LOST);
    query.discardTimer.mockResolvedValue(LOST);
    query.readRunningTimer.mockResolvedValue(ok(TIMER));
    const state = mountTimer();
    const result =
      action === 'stop'
        ? await state.stop({ timerId: TIMER.id })
        : await state.discard(TIMER.id);
    expect(result.isErr() && result.error.kind).toBe('failed');
  }
);

it('reads nothing after a refusal the server answered', async () => {
  query.startTimer.mockResolvedValue(
    err({ kind: 'refused', code: 'FORBIDDEN', message: 'no' })
  );
  await mountTimer().start({ taskId: 'task-1' });
  expect(query.readRunningTimer).not.toHaveBeenCalled();
  expect(query.refetch).not.toHaveBeenCalled();
});

it('re-reads the timer when another session changes it', async () => {
  mountTimer();
  await query.onChange?.({ timer: false, taskId: 'task-1' });
  expect(query.refetch).not.toHaveBeenCalled();
  await query.onChange?.({ timer: true, taskId: null });
  expect(query.refetch).toHaveBeenCalledOnce();
});
