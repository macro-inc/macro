import { queryClient } from '@queries/client';
import { createComputed, createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';

const notificationVisible = vi.hoisted(() => vi.fn());
vi.mock('@notifications/notification-open-trace', () => ({
  markNotificationTargetVisible: notificationVisible,
}));

vi.mock('@service-storage/client', () => ({
  storageServiceClient: {},
}));

vi.mock('@queries/messages/subscription', () => ({
  useMessageSubscription: () => {},
}));

import {
  getMessageTimelineQueryKey,
  type MessageTimelineData,
} from '@queries/messages/timeline';
import type { MessageTimelineEntry } from '@service-storage/messages';
import {
  createTargetMessageController,
  prepareUntargetedChannelWindow,
  TARGETED_MESSAGE_FLASH_MS,
} from '../create-target-message-controller';

afterEach(() => {
  queryClient.clear();
  notificationVisible.mockClear();
  vi.useRealTimers();
});

const CHANNEL = 'ch1';

function mount(init?: {
  targetMessageId?: string;
  targetReplyId?: string;
  restoreAroundMessageId?: string;
  readsRest?: boolean;
}) {
  return createRoot((dispose) => {
    const [keys, setKeys] = createSignal<string[]>([]);
    const [isReady, setIsReady] = createSignal(false);

    const controller = createTargetMessageController({
      channelId: () => CHANNEL,
      initialTargetMessageId: init?.targetMessageId,
      initialTargetMessageReplyId: init?.targetReplyId,
      restoreAroundMessageId: init?.restoreAroundMessageId,
      readsRest:
        init?.readsRest === undefined
          ? undefined
          : () => init.readsRest !== false,
      messageKeys: keys,
      isReady,
    });

    const ready = (loaded: string[]) => {
      setKeys(loaded);
      setIsReady(true);
    };

    return { controller, ready, setKeys, dispose };
  });
}

describe('notification visibility', () => {
  it('acknowledges only the active root after its scroll completes', () => {
    const { controller, ready, dispose } = mount({ targetMessageId: 'm1' });
    ready(['m1', 'm2']);
    controller.completePendingScroll('m2');
    expect(notificationVisible).not.toHaveBeenCalled();
    controller.completePendingScroll('m1');
    controller.completePendingScroll('m1');
    expect(notificationVisible).toHaveBeenCalledExactlyOnceWith(CHANNEL, 'm1');
    dispose();
  });

  it('acknowledges a reply only when the reply itself is positioned', () => {
    const { controller, ready, dispose } = mount({
      targetMessageId: 'm1',
      targetReplyId: 'r1',
    });
    ready(['m1']);
    controller.completePendingScroll('m1');
    controller.completePendingReplyScroll('m1', 'r2');
    expect(notificationVisible).not.toHaveBeenCalled();
    controller.completePendingReplyScroll('m1', 'r1');
    expect(notificationVisible).toHaveBeenCalledExactlyOnceWith(CHANNEL, 'r1');
    dispose();
  });
});

describe('construction', () => {
  it('does not read ThreadList inputs during construct (Channel.tsx TDZ)', () => {
    createRoot((dispose) => {
      const boom = (): never => {
        throw new Error('read during construct');
      };
      expect(() =>
        createTargetMessageController({
          channelId: () => CHANNEL,
          initialTargetMessageId: 'm1',
          initialTargetMessageReplyId: 'r1',
          messageKeys: boom,
          isReady: boom,
        })
      ).not.toThrow();
      dispose();
    });
  });
});

describe('flash timer', () => {
  it('releases the target after TARGETED_MESSAGE_FLASH_MS', () => {
    vi.useFakeTimers();
    const { controller, ready, dispose } = mount();
    ready(['m1']);
    controller.goToMessage('m1');
    controller.completePendingScroll('m1');
    expect(controller.activeTargetMessageId()).toBe('m1');

    vi.advanceTimersByTime(TARGETED_MESSAGE_FLASH_MS - 1);
    expect(controller.activeTargetMessageId()).toBe('m1');
    vi.advanceTimersByTime(1);
    expect(controller.activeTargetMessageId()).toBeUndefined();
    dispose();
  });

  it('a navigate mid-flash disposes the timer; the new target flashes on its own clock', () => {
    vi.useFakeTimers();
    const { controller, ready, dispose } = mount();
    ready(['m1', 'm2']);
    controller.goToMessage('m1');
    controller.completePendingScroll('m1');
    vi.advanceTimersByTime(TARGETED_MESSAGE_FLASH_MS / 2);

    controller.goToMessage('m2');
    controller.completePendingScroll('m2');
    vi.advanceTimersByTime(TARGETED_MESSAGE_FLASH_MS / 2 + 1);
    expect(controller.activeTargetMessageId()).toBe('m2');

    vi.advanceTimersByTime(TARGETED_MESSAGE_FLASH_MS / 2);
    expect(controller.activeTargetMessageId()).toBeUndefined();
    dispose();
  });

  it('unmount cancels a running flash', () => {
    vi.useFakeTimers();
    const { controller, ready, dispose } = mount();
    ready(['m1']);
    controller.goToMessage('m1');
    controller.completePendingScroll('m1');
    dispose();
    expect(() =>
      vi.advanceTimersByTime(TARGETED_MESSAGE_FLASH_MS)
    ).not.toThrow();
    controller.reset();
    expect(controller.activeTargetMessageId()).toBe('m1');
  });
});

describe('readiness', () => {
  it('clears a nested target root row only once the ThreadList is ready', () => {
    const { controller, ready, dispose } = mount({
      targetMessageId: 'm1',
      targetReplyId: 'r1',
    });
    expect(controller.pendingScrollTargetId()).toBe('m1');
    expect(controller.pendingTargetReplyId()).toBe('r1');
    expect(controller.hasPendingElementScroll()).toBe(true);

    ready(['m1']);
    expect(controller.pendingScrollTargetId()).toBeUndefined();
    expect(controller.pendingTargetReplyId()).toBe('r1');
    expect(controller.hasPendingElementScroll()).toBe(true);
    dispose();
  });

  it('waits for the target to be in the loaded window', () => {
    const { controller, ready, setKeys, dispose } = mount({
      targetMessageId: 'm1',
      targetReplyId: 'r1',
    });
    ready(['m0']);
    expect(controller.pendingScrollTargetId()).toBe('m1');
    setKeys(['m0', 'm1']);
    expect(controller.pendingScrollTargetId()).toBeUndefined();
    dispose();
  });

  it('never clears a root-only target on readiness; only its ack does', () => {
    const { controller, ready, dispose } = mount({ targetMessageId: 'm1' });
    ready(['m1']);
    expect(controller.pendingScrollTargetId()).toBe('m1');
    controller.completePendingScroll('m1');
    expect(controller.pendingScrollTargetId()).toBeUndefined();
    expect(controller.hasPendingElementScroll()).toBe(false);
    dispose();
  });
});

describe('pagination restore', () => {
  const aroundData: MessageTimelineData = {
    pageParams: [null],
    pages: [
      {
        entries: [],
        next_cursor: { id: 'next', created_at: '2024-01-01T00:00:00Z' },
        previous_cursor: { id: 'prev', created_at: '2024-01-01T00:00:00Z' },
      },
    ],
  };

  it('promotes the around-query to the default query on the scroll ack and clears the anchor', () => {
    queryClient.setQueryData(
      getMessageTimelineQueryKey({ type: 'channel', id: CHANNEL }, 'm1'),
      aroundData
    );
    const { controller, ready, dispose } = mount({ targetMessageId: 'm1' });
    ready(['m1']);
    expect(controller.loadAroundMessageId()).toBe('m1');

    controller.completePendingScroll('m1');
    expect(
      queryClient.getQueryData(
        getMessageTimelineQueryKey({ type: 'channel', id: CHANNEL }, null)
      )
    ).toEqual(aroundData);
    expect(
      queryClient.getQueryData(
        getMessageTimelineQueryKey({ type: 'channel', id: CHANNEL }, 'm1')
      )
    ).toBeUndefined();
    expect(controller.loadAroundMessageId()).toBeUndefined();
    dispose();
  });

  it('keeps the window when the scroll ack promotes it', () => {
    queryClient.setQueryData(
      getMessageTimelineQueryKey({ type: 'channel', id: CHANNEL }, 'm1'),
      aroundData
    );
    const { controller, ready, dispose } = mount({ targetMessageId: 'm1' });
    ready(['m1']);
    const window = controller.windowKey();

    controller.completePendingScroll('m1');
    expect(controller.loadAroundMessageId()).toBeUndefined();
    expect(controller.windowKey()).toBe(window);
    dispose();
  });

  it('keeps the anchor when there is nothing to restore', () => {
    const { controller, ready, dispose } = mount({ targetMessageId: 'm1' });
    ready(['m1']);
    controller.completePendingScroll('m1');
    expect(controller.loadAroundMessageId()).toBe('m1');
    dispose();
  });
});

describe('window key', () => {
  it('names a new window for a target outside the loaded one', () => {
    const { controller, ready, dispose } = mount();
    ready(['m1']);
    const latest = controller.windowKey();

    controller.goToMessage('m1');
    expect(controller.windowKey()).toBe(latest);
    controller.goToMessage('old');
    expect(controller.windowKey()).not.toBe(latest);
    dispose();
  });

  it('never shows a new target with the window it replaced', () => {
    const { controller, ready, dispose } = mount();
    ready(['m1']);
    const latest = controller.windowKey();
    const seen: [string | undefined, number][] = [];
    createRoot(() =>
      createComputed(() =>
        seen.push([controller.loadAroundMessageId(), controller.windowKey()])
      )
    );

    controller.goToMessage('old');
    expect(seen).not.toContainEqual(['old', latest]);
    dispose();
  });

  it('names a new latest window when a missing target falls back to it', () => {
    const { controller, ready, dispose } = mount();
    ready(['m1']);
    const latest = controller.windowKey();

    controller.goToMessage('missing');
    controller.reset();
    expect(controller.loadAroundMessageId()).toBeUndefined();
    expect(controller.windowKey()).not.toBe(latest);
    dispose();
  });
});

describe('history restore window', () => {
  const DEFAULT_KEY = getMessageTimelineQueryKey(
    { type: 'channel', id: CHANNEL },
    null
  );
  const cursor = { id: 'c', created_at: '2024-01-01T00:00:00Z' };
  const time = '2024-01-01T00:00:00Z';
  const message = (id: string): MessageTimelineEntry => ({
    type: 'message',
    message: {
      id,
      parent: { type: 'channel', id: CHANNEL },
      thread_id: null,
      sender_id: 'user-1',
      mentions: [],
      content: id,
      created_at: time,
      updated_at: time,
      attachments: [],
      reactions: [],
      state: {
        root_id: id,
        user_id: 'user-1',
        resolved: false,
        anchor: null,
        created_at: time,
        updated_at: time,
      },
      thread: { preview: [], reply_count: 0, latest_reply_at: null },
    },
  });
  /** A window promoted from an earlier load-around: it has newer pages. */
  const promotedWindow = (ids: string[]): MessageTimelineData => ({
    pageParams: [null],
    pages: [
      {
        entries: ids.map(message),
        next_cursor: cursor,
        previous_cursor: cursor,
      },
    ],
  });

  it('keeps a cached window that still holds the restored row', () => {
    const window = promotedWindow(['m1', 'm2']);
    queryClient.setQueryData(DEFAULT_KEY, window);
    expect(prepareUntargetedChannelWindow(CHANNEL, 'm2')).toBeUndefined();
    expect(queryClient.getQueryData(DEFAULT_KEY)).toEqual(window);
  });

  it('loads around a restored row the cached window no longer holds', () => {
    queryClient.setQueryData(DEFAULT_KEY, promotedWindow(['m1', 'm2']));
    expect(prepareUntargetedChannelWindow(CHANNEL, 'm9')).toBe('m9');
    // The stale window is gone, so a later open at latest starts from the bottom.
    expect(queryClient.getQueryData(DEFAULT_KEY)).toBeUndefined();
  });

  it('loads around a restored row on the device path, whatever REST cached', () => {
    const window = promotedWindow(['m1', 'm2']);
    queryClient.setQueryData(DEFAULT_KEY, window);
    // The device opens on its own latest window, which REST's cache says
    // nothing about, so the restore loads around its row.
    expect(prepareUntargetedChannelWindow(CHANNEL, 'm2', false)).toBe('m2');
  });

  it('opens at latest without a restored row', () => {
    queryClient.setQueryData(DEFAULT_KEY, promotedWindow(['m1']));
    expect(prepareUntargetedChannelWindow(CHANNEL, undefined)).toBeUndefined();
    expect(queryClient.getQueryData(DEFAULT_KEY)).toBeUndefined();
  });

  it('promotes the restore window once positioned, without a target or notification', () => {
    const around = promotedWindow(['m8', 'm9']);
    queryClient.setQueryData(
      getMessageTimelineQueryKey({ type: 'channel', id: CHANNEL }, 'm9'),
      around
    );
    const { controller, ready, dispose } = mount({
      restoreAroundMessageId: 'm9',
    });
    expect(controller.loadAroundMessageId()).toBe('m9');
    expect(controller.activeTargetMessageId()).toBeUndefined();

    ready(['m8', 'm9']);
    controller.completeRestore();
    expect(queryClient.getQueryData(DEFAULT_KEY)).toEqual(around);
    expect(controller.loadAroundMessageId()).toBeUndefined();
    expect(controller.activeTargetMessageId()).toBeUndefined();
    expect(notificationVisible).not.toHaveBeenCalled();
    dispose();
  });

  it('keeps a device restore window once positioned, whatever REST cached', () => {
    const aroundKey = getMessageTimelineQueryKey(
      { type: 'channel', id: CHANNEL },
      'm9'
    );
    queryClient.setQueryData(aroundKey, promotedWindow(['m8', 'm9']));
    const { controller, ready, dispose } = mount({
      restoreAroundMessageId: 'm9',
      readsRest: false,
    });

    ready(['m8', 'm9']);
    controller.completeRestore();
    // Clearing the load-around would send the device to its latest window.
    expect(controller.loadAroundMessageId()).toBe('m9');
    expect(queryClient.getQueryData(DEFAULT_KEY)).toBeUndefined();
    dispose();
  });
});
