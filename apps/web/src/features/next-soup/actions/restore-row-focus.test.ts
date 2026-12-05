import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { focusRestoredRow } from './restore-row-focus';

function deferred() {
  let resolve!: () => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<void>((done, fail) => {
    resolve = done;
    reject = fail;
  });
  return { promise, resolve, reject };
}

function restore() {
  return createRoot((dispose) => {
    const [listed, setListed] = createSignal<string>();
    const [cursor, setCursor] = createSignal<string | undefined>('next');
    const focus = vi.fn();
    const write = deferred();
    const restored = focusRestoredRow({
      listed,
      cursor,
      focus,
      undone: write.promise,
    });
    return { setListed, setCursor, focus, write, restored, dispose };
  });
}

describe('focusRestoredRow after a slow Undo write', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('waits for the row from when the write settles', async () => {
    const undo = restore();

    await vi.advanceTimersByTimeAsync(5_000);
    undo.write.resolve();
    await vi.advanceTimersByTimeAsync(1_000);
    undo.setListed('restored');
    await undo.restored;
    expect(undo.focus).toHaveBeenCalledExactlyOnceWith('restored');
    undo.dispose();
  });

  it('stops waiting two seconds after the write settles', async () => {
    const undo = restore();

    undo.write.resolve();
    await vi.advanceTimersByTimeAsync(2_000);
    undo.setListed('restored');
    await undo.restored;
    expect(undo.focus).not.toHaveBeenCalled();
    undo.dispose();
  });

  it('stops waiting two seconds after the write fails', async () => {
    const undo = restore();

    undo.write.reject(new Error('refused'));
    await vi.advanceTimersByTimeAsync(2_000);
    undo.setListed('restored');
    await undo.restored;
    expect(undo.focus).not.toHaveBeenCalled();
    undo.dispose();
  });

  it('leaves a cursor moved before the write settles', async () => {
    const undo = restore();

    undo.setCursor('later');
    undo.write.resolve();
    undo.setListed('restored');
    await undo.restored;
    expect(undo.focus).not.toHaveBeenCalled();
    undo.dispose();
  });
});
