import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import type { Client } from '@urql/core';
import { ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { TimeTrackingContextProvider } from '../context/time-tracking-context';
import type { RunningTimerState } from '../primitives/running-timer';
import type { RunningTimer } from '../queries/timer';
import { TaskTimerButton } from './task-timer-button';

vi.mock('../primitives/create-task-time', () => ({
  createTimeEntryWrites: () => ({ update: vi.fn(), remove: vi.fn() }),
}));

const RUNNING: RunningTimer = {
  id: 'timer-1',
  taskId: 'task-1',
  startedAt: '2026-11-23T10:00:00.000Z',
  plannedSessionId: null,
  task: { __typename: 'GraphqlSoupDocument', id: 'task-1', name: 'Wireframes' },
};

afterEach(cleanup);

/** The shared timer, still reading what runs until `settle` says. */
function loadingTimer() {
  const [timer, setTimer] = createSignal<RunningTimer>();
  const [pending, setPending] = createSignal(true);
  const start = vi.fn<RunningTimerState['start']>(() =>
    Promise.resolve(ok({ kind: 'committed' as const, data: undefined }))
  );
  const stop = vi.fn<RunningTimerState['stop']>(() =>
    Promise.resolve(ok({ kind: 'committed' as const, data: undefined }))
  );
  const state: RunningTimerState = {
    timer,
    seconds: () => (timer() ? 7 * 60 + 5 : 0),
    now: () => Date.now(),
    pending,
    busy: () => false,
    offline: () => false,
    start,
    stop,
    discard: vi.fn(),
    exclusive: vi.fn(),
  };
  const settle = (running?: RunningTimer) => {
    setTimer(running);
    setPending(false);
  };
  return { state, start, stop, settle, setTimer };
}

function renderButton(runningTimer: RunningTimerState): void {
  render(() => (
    <TimeTrackingContextProvider
      value={{
        client: () => ({}) as Client,
        cacheHost: () => undefined,
        viewerId: () => 'macro|author@example.com',
        runningTimer,
      }}
    >
      <TaskTimerButton taskId="task-1" />
    </TimeTrackingContextProvider>
  ));
}

it('keeps Start disabled while the running timer is still being read', () => {
  const { state, start, settle } = loadingTimer();
  renderButton(state);

  const button = screen.getByRole<HTMLButtonElement>('button', {
    name: 'Start timer',
  });
  expect(button.disabled).toBe(true);
  fireEvent.click(button);
  expect(start).not.toHaveBeenCalled();

  settle(RUNNING);
  const stop = screen.getByRole('button', {
    name: 'Stop the timer at 0:07:05',
  });
  expect(stop.textContent).toContain('7:05');
});

it('offers Start once the read shows no timer running', () => {
  const { state, settle } = loadingTimer();
  renderButton(state);

  settle(undefined);
  const button = screen.getByRole<HTMLButtonElement>('button', {
    name: 'Start timer',
  });
  expect(button.disabled).toBe(false);
});

it('lets Stop through while the read is pending on the timed task', () => {
  const { state, stop, setTimer } = loadingTimer();
  setTimer(RUNNING);
  renderButton(state);

  const button = screen.getByRole<HTMLButtonElement>('button', {
    name: 'Stop the timer at 0:07:05',
  });
  expect(button.disabled).toBe(false);
  fireEvent.click(button);
  expect(stop).toHaveBeenCalledOnce();
});
