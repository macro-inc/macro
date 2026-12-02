import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { InboxEmailThread } from './inbox-email-thread';

const mocks = vi.hoisted(() => ({
  /** The thread ids the thread's query was asked for. */
  queried: [] as string[],
  refetch: vi.fn(async () => {}),
}));

// The thread's own query and source, at the query boundary.
vi.mock('@queries/email/thread', () => ({
  useThreadQuery: (threadId: () => string) => {
    mocks.queried.push(threadId());
    return {
      isError: false,
      isLoading: false,
      error: null,
      refetch: mocks.refetch,
    };
  },
}));
vi.mock('../email-thread/queries/thread-source', () => ({
  createEmailThreadSource: (threadId: () => string) => ({
    id: threadId,
    thread: () => ({
      db_id: threadId(),
      messages: [{ subject: 'Re: Office visit', is_draft: false }],
    }),
    isLocalDraft: () => false,
  }),
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({ source: 'notifications' }),
}));
// The two real components the entry composes: what it hands each is the
// contract under test.
vi.mock('@block-email/component/EmailThreadLoadGate', () => ({
  EmailThreadLoadGate: (props: {
    threadId: string;
    holdRead?: boolean;
    isLocalDraft?: boolean;
    children: JSX.Element;
  }) => (
    <div
      data-testid="load-gate"
      data-thread={props.threadId}
      data-hold-read={String(props.holdRead)}
    >
      {props.children}
    </div>
  ),
}));
vi.mock('../email-thread/email-thread', () => ({
  EmailThread: (props: {
    title: string;
    hideSubject?: boolean;
    holdOpenSignals?: boolean;
    threadId: () => string;
    frame?: (content: () => JSX.Element) => JSX.Element;
  }) => (
    <div
      data-testid="email-thread"
      data-thread={props.threadId()}
      data-title={props.title}
      data-hide-subject={String(props.hideSubject)}
      data-hold-open-signals={String(props.holdOpenSignals)}
    >
      {props.frame?.(() => (
        <p>The thread’s messages</p>
      ))}
    </div>
  ),
}));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.queried.length = 0;
});
afterEach(cleanup);

it('holds the thread’s read and its open signals until the card is opened', () => {
  const [opened, setOpened] = createSignal(false);
  render(() => <InboxEmailThread threadId="thread-1" opened={opened()} />);

  const gate = screen.getByTestId('load-gate');
  const thread = screen.getByTestId('email-thread');
  expect(mocks.queried).toEqual(['thread-1']);
  expect(gate.getAttribute('data-thread')).toBe('thread-1');
  expect(thread.getAttribute('data-thread')).toBe('thread-1');
  // In view only: unread, and no sender is told their mail was opened.
  expect(gate.getAttribute('data-hold-read')).toBe('true');
  expect(thread.getAttribute('data-hold-open-signals')).toBe('true');

  setOpened(true);
  expect(gate.getAttribute('data-hold-read')).toBe('false');
  expect(thread.getAttribute('data-hold-open-signals')).toBe('false');
  // Released in place: the thread is the one that was mounted.
  expect(screen.getByTestId('email-thread')).toBe(thread);
});

it('shows the thread without its subject, which the card’s header carries, inside the card’s frame', () => {
  render(() => <InboxEmailThread threadId="thread-1" opened={false} />);

  const thread = screen.getByTestId('email-thread');
  expect(thread.getAttribute('data-hide-subject')).toBe('true');
  // The thread still knows its name, for what the view passes it on to.
  expect(thread.getAttribute('data-title')).toBe('Office visit');
  // The frame caps the thread's height: it scrolls inside the card.
  expect(
    screen.getByText('The thread’s messages').parentElement?.className
  ).toContain('max-h-');
});
