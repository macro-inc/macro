import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { OverLimitDialog } from './over-limit-dialog';

const STARTED = new Date(2026, 10, 23, 9, 0, 40);
const HOUR_MS = 60 * 60 * 1000;

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

it('refuses a stop time that rounds to no time, since it would log nothing', () => {
  const onChoose = vi.fn();
  render(() => (
    <OverLimitDialog
      open
      onOpenChange={() => undefined}
      taskName="Wireframes"
      startedAt={STARTED.toISOString()}
      nowMs={STARTED.getTime() + 9 * HOUR_MS}
      onChoose={onChoose}
    />
  ));
  const field = screen.getByLabelText<HTMLInputElement>('When you stopped');
  const logUntil = () =>
    screen.getByRole<HTMLButtonElement>('button', {
      name: /^Set when you stopped/,
    });

  fireEvent.input(field, { target: { value: '2026-11-23T09:01' } });
  expect(logUntil().disabled).toBe(true);

  fireEvent.input(field, { target: { value: '2026-11-23T09:02' } });
  expect(logUntil().disabled).toBe(false);
  expect(logUntil().textContent).toContain('1m');
  fireEvent.click(logUntil());
  expect(onChoose).toHaveBeenCalledWith({
    kind: 'stopped-at',
    endedAt: new Date(2026, 10, 23, 9, 2).toISOString(),
  });
});
