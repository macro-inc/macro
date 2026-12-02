import { useMessageSubscription } from '@queries/messages/subscription';
import type { MessageListItem } from '@service-storage/messages';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { InboxMessageThread } from './inbox-message-thread';

const mocks = vi.hoisted(() => ({
  track: vi.fn(),
  invalidate: vi.fn(),
  /** The ids each read of a first message asked for. */
  asked: [] as string[][],
}));

// The read of the thread's first message, at the query boundary.
const [root, setRoot] = createStore<{
  isPending: boolean;
  data: MessageListItem[] | undefined;
}>({ isPending: true, data: undefined });
vi.mock('@queries/messages/timeline', () => ({
  useMessageTimelineByIdsQuery: (_parent: unknown, ids: () => string[]) => {
    mocks.asked.push(ids());
    return root;
  },
}));
// Tracking a parent is what lists the reader among its live viewers.
vi.mock('@service-connection/client', () => ({
  useEntitySubscription: mocks.track,
}));
vi.mock('@queries/client', () => ({
  queryClient: { invalidateQueries: mocks.invalidate },
}));
// The channel's thread, which tracks its channel through its replies' read.
vi.mock('@channel/StandaloneThread', () => ({
  EditableThread: (props: { messageId: string; expanded?: boolean }) => {
    useMessageSubscription(() => ({ type: 'channel', id: 'channel' }));
    return (
      <div data-testid="thread" data-expanded={String(props.expanded)}>
        {props.messageId}
      </div>
    );
  },
}));

const message = { id: 'root' } as MessageListItem;

beforeEach(() => {
  vi.clearAllMocks();
  mocks.asked.length = 0;
  setRoot({ isPending: true, data: undefined });
});
afterEach(cleanup);

function mount(expanded = false) {
  const [revision, setRevision] = createSignal('rev-1');
  render(() => (
    <InboxMessageThread
      channelId="channel"
      messageId="root"
      revision={revision()}
      expanded={expanded}
      fallback={<p>What the notification says</p>}
    />
  ));
  return { setRevision };
}

it('shows what the notification says until the message arrives, then the message', () => {
  mount();

  // Never a blank card: the row's own text holds the place.
  expect(screen.getByText('What the notification says')).toBeTruthy();
  expect(screen.queryByTestId('thread')).toBeNull();
  expect(mocks.asked).toEqual([['root']]);

  setRoot({ isPending: false, data: [message] });
  expect(screen.getByTestId('thread').textContent).toBe('root');
  expect(screen.queryByText('What the notification says')).toBeNull();
});

it('keeps what the notification says when the message can’t be shown', () => {
  mount();

  // The read failed with nothing to show.
  setRoot({ isPending: false, data: undefined });
  expect(screen.getByText('What the notification says')).toBeTruthy();
  expect(screen.queryByTestId('thread')).toBeNull();

  // The read answered without the message: deleted, or out of reach.
  setRoot({ isPending: false, data: [] });
  expect(screen.getByText('What the notification says')).toBeTruthy();
  expect(screen.queryByTestId('thread')).toBeNull();
});

it('mounts the thread untracked, with its replies open when the row asks', () => {
  setRoot({ isPending: false, data: [message] });
  mount(true);

  expect(screen.getByTestId('thread').getAttribute('data-expanded')).toBe(
    'true'
  );
  // The thread asked to track its channel, and the card held it back.
  expect(mocks.track).not.toHaveBeenCalled();
});

it('reads the thread again as it mounts and when its row has news', () => {
  const { setRevision } = mount();
  const parent = { type: 'channel', id: 'channel' };
  const reads = [
    [
      { queryKey: ['messages', 'messagesByIds', parent] },
      { cancelRefetch: false },
    ],
    [
      { queryKey: ['messages', 'threadReplies', parent] },
      { cancelRefetch: false },
    ],
  ];
  expect(mocks.invalidate.mock.calls).toEqual(reads);

  setRevision('rev-2');
  expect(mocks.invalidate.mock.calls).toEqual([...reads, ...reads]);
});
