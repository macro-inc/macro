import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  COPY_WINDOW_MS,
  createGuestClipboard,
  type LocalClipboard,
} from './guest-clipboard';

/** This computer's clipboard: what was written, and how many writes were asked for. */
function localClipboard() {
  const written: string[] = [];
  let asked = 0;
  const local: LocalClipboard = {
    write: async (text) => {
      asked += 1;
      written.push(await text);
    },
  };
  return { local, written, asked: () => asked };
}

function setup() {
  const clipboard = localClipboard();
  let dispose = () => {};
  const guest = createRoot((done) => {
    dispose = done;
    return createGuestClipboard({ local: clipboard.local });
  });
  return { ...clipboard, guest, dispose };
}

afterEach(() => {
  vi.useRealTimers();
});

describe('createGuestClipboard', () => {
  it('asks for the write inside the copy, and fills it with what the guest copied', async () => {
    vi.useFakeTimers();
    const { guest, written, asked, dispose } = setup();
    guest.copied();
    expect(asked()).toBe(1);
    await vi.advanceTimersByTimeAsync(400);
    guest.received('Invoice #2041');
    await vi.advanceTimersByTimeAsync(0);
    expect(written).toEqual(['Invoice #2041']);
    dispose();
  });

  it('writes nothing when the guest says nothing in time, and ignores what it says later', async () => {
    vi.useFakeTimers();
    const { guest, written, dispose } = setup();
    guest.copied();
    await vi.advanceTimersByTimeAsync(COPY_WINDOW_MS);
    guest.received('too late');
    await vi.advanceTimersByTimeAsync(0);
    expect(written).toEqual([]);
    dispose();
  });

  it('never writes a guest clipboard that came without a copy', async () => {
    vi.useFakeTimers();
    const { guest, written, asked, dispose } = setup();
    guest.received('the agent copied this');
    await vi.advanceTimersByTimeAsync(0);
    expect(asked()).toBe(0);
    expect(written).toEqual([]);
    dispose();
  });

  it('one answer fills only the latest copy', async () => {
    vi.useFakeTimers();
    const { guest, written, dispose } = setup();
    guest.copied();
    guest.copied();
    guest.received('second');
    guest.received('stray');
    await vi.advanceTimersByTimeAsync(0);
    expect(written).toEqual(['second']);
    dispose();
  });
});
