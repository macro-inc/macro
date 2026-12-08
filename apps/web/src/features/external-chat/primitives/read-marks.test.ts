import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createChatReadMarks } from './read-marks';

function setup(initial: { shown: boolean; atBottom: boolean }) {
  const [shown, setShown] = createSignal(initial.shown);
  let atBottom = initial.atBottom;
  let reads = 0;
  const { markRead, dispose } = createRoot((dispose) => ({
    markRead: createChatReadMarks({
      shown,
      atBottom: () => atBottom,
      markRead: () => {
        reads += 1;
      },
    }),
    dispose,
  }));
  return {
    markRead,
    dispose,
    setShown,
    setAtBottom: (value: boolean) => {
      atBottom = value;
    },
    reads: () => reads,
  };
}

const showWindow = () => document.dispatchEvent(new Event('visibilitychange'));

describe('createChatReadMarks', () => {
  it('marks read as rows arrive and as the window shows, while on screen', () => {
    const chat = setup({ shown: true, atBottom: true });
    chat.markRead();
    showWindow();
    expect(chat.reads()).toBe(2);
    chat.dispose();
  });

  it('marks nothing read in a parked tab, then once when it shows at the bottom', () => {
    const chat = setup({ shown: false, atBottom: true });
    chat.markRead();
    showWindow();
    expect(chat.reads()).toBe(0);

    chat.setShown(true);
    expect(chat.reads()).toBe(1);
    chat.dispose();
  });

  it('leaves messages unread when its tab shows scrolled up', () => {
    const chat = setup({ shown: false, atBottom: false });
    chat.setShown(true);
    expect(chat.reads()).toBe(0);
    chat.dispose();
  });
});
