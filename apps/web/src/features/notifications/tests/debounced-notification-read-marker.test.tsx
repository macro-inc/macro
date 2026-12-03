import {
  type AgentArrivals,
  AgentArrivalsProvider,
  createAgentArrivals,
  OPENED_BY_AGENT,
} from '@app/features/agent-navigation/context/agent-arrivals';
import type { Entry, PaneId } from '@app/lib/split-router';
import { PaneContext } from '@app/lib/split-router/solid/context';
import { render } from '@solidjs/testing-library';
import { createRoot, type JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  EmailReadMarker,
  makeDebouncedChannelNotificationReadMarker,
  NotificationReadMarker,
} from '../components/NotificationReadMarker';
import type { NotificationSource } from '../notification-source';

const mocks = vi.hoisted(() => ({
  markInBackground: vi.fn(async () => {}),
  markThread: vi.fn(),
  markReadOnOpen: true,
}));
vi.mock('@app/preferences/email-read-on-open', () => ({
  markEmailReadOnOpen: () => mocks.markReadOnOpen,
}));
vi.mock('../notification-helpers', () => ({
  markNotificationsForEntityAsReadInBackground: mocks.markInBackground,
}));
vi.mock('@queries/email/thread', () => ({
  useMarkThreadAsSeenMutation: () => ({ mutate: mocks.markThread }),
}));

const source = {} as NotificationSource;
let dispose: (() => void) | undefined;
beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  mocks.markReadOnOpen = true;
  vi.useRealTimers();
});

describe('background notification read markers', () => {
  it('marks ready content immediately without scheduling a timer', () => {
    const view = render(() => (
      <NotificationReadMarker
        notificationSource={source}
        entity={{ type: 'chat', id: 'chat' }}
      />
    ));
    dispose = view.unmount;
    expect(mocks.markInBackground).toHaveBeenCalledExactlyOnceWith(source, {
      type: 'chat',
      id: 'chat',
    });
    expect(vi.getTimerCount()).toBe(0);
  });

  it('marks email immediately and does not repeat the read while it stays mounted', async () => {
    const view = render(() => (
      <EmailReadMarker
        notificationSource={source}
        threadId="thread"
        unread={() => true}
      />
    ));
    dispose = view.unmount;
    expect(mocks.markThread).toHaveBeenCalledExactlyOnceWith({
      threadId: 'thread',
      unread: true,
    });
    await vi.advanceTimersByTimeAsync(2_000);
    expect(mocks.markThread).toHaveBeenCalledTimes(1);
  });

  it('clears the notifications of an email but leaves it unread when marking read on open is off', () => {
    mocks.markReadOnOpen = false;
    const view = render(() => (
      <EmailReadMarker
        notificationSource={source}
        threadId="thread"
        unread={() => false}
      />
    ));
    dispose = view.unmount;
    expect(mocks.markInBackground).toHaveBeenCalledExactlyOnceWith(source, {
      type: 'email_thread',
      id: 'thread',
    });
    expect(mocks.markThread).not.toHaveBeenCalled();
  });

  it('does not mark a delayed read once the marker unmounts', async () => {
    const view = render(() => (
      <NotificationReadMarker
        notificationSource={source}
        entity={{ type: 'channel', id: 'channel' }}
        debounceTime={10}
      />
    ));
    view.unmount();
    await vi.advanceTimersByTimeAsync(10);
    expect(mocks.markInBackground).not.toHaveBeenCalled();
  });

  it('routes automatic entity reads through the rejection-handling helper', async () => {
    const view = render(() => (
      <NotificationReadMarker
        notificationSource={source}
        entity={{ type: 'document', id: 'doc' }}
        debounceTime={10}
      />
    ));
    dispose = view.unmount;
    await vi.advanceTimersByTimeAsync(10);
    expect(mocks.markInBackground).toHaveBeenCalledExactlyOnceWith(source, {
      type: 'document',
      id: 'doc',
    });
  });

  it('coalesces imperative channel reads through the rejection-handling helper', async () => {
    const trigger = createRoot((cleanup) => {
      dispose = cleanup;
      return makeDebouncedChannelNotificationReadMarker({
        notificationSource: source,
        channelId: 'channel',
        debounceTime: 10,
      });
    });
    trigger();
    trigger();
    trigger();
    await vi.advanceTimersByTimeAsync(10);
    expect(mocks.markInBackground).toHaveBeenCalledExactlyOnceWith(source, {
      type: 'channel',
      id: 'channel',
    });
  });

  it('keeps email read marking independent of pending notification work', async () => {
    let complete!: () => void;
    mocks.markInBackground.mockImplementationOnce(
      () =>
        new Promise<void>((resolve) => {
          complete = resolve;
        })
    );
    const view = render(() => (
      <EmailReadMarker
        notificationSource={source}
        threadId="thread"
        debounceTime={10}
        unread={() => false}
      />
    ));
    dispose = view.unmount;
    await vi.advanceTimersByTimeAsync(10);
    expect(mocks.markInBackground).toHaveBeenCalledExactlyOnceWith(source, {
      type: 'email_thread',
      id: 'thread',
    });
    expect(mocks.markThread).toHaveBeenCalledExactlyOnceWith({
      threadId: 'thread',
      unread: false,
    });
    complete();
  });
});

const AGENT_ENTRY: Entry = {
  id: 'entry-1',
  location: { route: { matches: [{ id: 'drive-document', params: {} }] } },
  meta: { ...OPENED_BY_AGENT },
};

describe('read markers in a pane an agent opened', () => {
  function inAgentPane(arrivals: AgentArrivals, children: () => JSX.Element) {
    return (
      <AgentArrivalsProvider arrivals={arrivals}>
        <PaneContext.Provider
          value={{
            pane: () => 'pane-1' as PaneId,
            entry: () => AGENT_ENTRY,
            depth: () => 0,
          }}
        >
          {children()}
        </PaneContext.Provider>
      </AgentArrivalsProvider>
    );
  }

  it('wait until the person touches the pane', () => {
    const arrivals = createAgentArrivals();
    const view = render(() =>
      inAgentPane(arrivals, () => (
        <NotificationReadMarker
          notificationSource={source}
          entity={{ type: 'document', id: 'doc' }}
        />
      ))
    );
    dispose = view.unmount;
    expect(mocks.markInBackground).not.toHaveBeenCalled();

    arrivals.release('pane-1' as PaneId);

    expect(mocks.markInBackground).toHaveBeenCalledExactlyOnceWith(source, {
      type: 'document',
      id: 'doc',
    });
  });

  it('keep an email thread unseen until then too', () => {
    const arrivals = createAgentArrivals();
    const view = render(() =>
      inAgentPane(arrivals, () => (
        <EmailReadMarker
          notificationSource={source}
          threadId="thread"
          debounceTime={0}
          unread={() => false}
        />
      ))
    );
    dispose = view.unmount;
    expect(mocks.markThread).not.toHaveBeenCalled();
    expect(mocks.markInBackground).not.toHaveBeenCalled();

    arrivals.release('pane-1' as PaneId);

    expect(mocks.markThread).toHaveBeenCalledOnce();
  });

  it('keep the read-on-open choice the thread opened with', () => {
    const arrivals = createAgentArrivals();
    const view = render(() =>
      inAgentPane(arrivals, () => (
        <EmailReadMarker
          notificationSource={source}
          threadId="thread"
          debounceTime={0}
          unread={() => false}
        />
      ))
    );
    dispose = view.unmount;
    mocks.markReadOnOpen = false;

    arrivals.release('pane-1' as PaneId);

    expect(mocks.markThread).toHaveBeenCalledOnce();
  });
});
