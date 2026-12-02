import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { type Accessor, createSignal, type JSX, Show } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import { EmailThreadStateProvider } from '../context/email-thread-state-context';
import { EmailThreadViewProvider } from '../context/email-thread-view-context';
import type { EmailThread } from '../core/email-thread';
import {
  createEmailThreadState,
  type EmailThreadState,
} from '../primitives/email-thread-state';
import { createThreadNavigation } from '../primitives/thread-navigation';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { MessageList } from './message-list';

vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({
    StaticMarkdownContext: (props: { children: JSX.Element }) => (
      <>{props.children}</>
    ),
  })
);
vi.mock('@ui/components/CollapseTransition', () => ({
  CollapseTransition: (props: { open: boolean; children: JSX.Element }) => (
    <Show when={props.open}>{props.children}</Show>
  ),
}));
vi.mock('@core/component/FloatingInputLoader', () => ({
  FloatingInputLoader: () => null,
}));
vi.mock('../../email-message/views/email-message', () => ({
  EmailMessageView: (props: {
    message: EmailMessage;
    children?: JSX.Element;
  }) => <article data-message={props.message.db_id}>{props.children}</article>,
}));
vi.mock('./thread-reply-input', () => ({
  ThreadReplyInput: (props: {
    replyingTo: Accessor<EmailMessage | undefined>;
    setShowReply?: (open: boolean) => void;
  }) => (
    <div data-reply-to={props.replyingTo()?.db_id}>
      <textarea aria-label="Reply" />
      <button type="button" onClick={() => props.setShowReply?.(false)}>
        Close reply
      </button>
    </div>
  ),
}));
vi.mock('./bottom-reply-buttons', () => ({
  BottomReplyButtons: (props: { lastMessage: EmailMessage }) => (
    <button type="button" data-bottom-reply={props.lastMessage.db_id}>
      Reply...
    </button>
  ),
}));

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderThread(initial: EmailThread) {
  const [snapshot, setSnapshot] = createSignal<EmailThread | undefined>(
    initial
  );
  const threadContext = createThreadContext({ thread: snapshot });
  let state!: EmailThreadState;
  render(() => {
    state = createEmailThreadState(threadContext);
    const navigation = createThreadNavigation(
      { threadId: () => 'thread' },
      state,
      threadContext
    );
    return (
      <EmailThreadViewProvider
        value={{
          thread: threadContext,
          compose: createComposeContext(),
          rendering: {},
        }}
      >
        <EmailThreadStateProvider value={state}>
          <MessageList
            initialLoadComplete
            showMiddleMessages={navigation.showMiddleMessages()}
            hiddenChipFocused={false}
            allowRowHover
            onHiddenChipFocus={() => {}}
            onOpenMiddle={() => {}}
          />
        </EmailThreadStateProvider>
      </EmailThreadViewProvider>
    );
  });
  return { setSnapshot, state };
}

const replyTarget = () =>
  document.querySelector<HTMLElement>('[data-reply-to]')?.dataset.replyTo;
const bottomReplyTarget = () =>
  document.querySelector<HTMLElement>('[data-bottom-reply]')?.dataset
    .bottomReply;

it('keeps an open reply, its focus and text in place when new mail arrives', () => {
  const read = [message('a'), message('b')];
  const { setSnapshot, state } = renderThread(thread(read));
  state.messages.setBottomReplyOpen(true);

  const field = screen.getByLabelText<HTMLTextAreaElement>('Reply');
  field.focus();
  field.value = 'Half a reply';
  expect(replyTarget()).toBe('b');

  setSnapshot(thread([...read, message('c', { is_read: false })]));
  expect(screen.getByLabelText('Reply')).toBe(field);
  expect(document.activeElement).toBe(field);
  expect(field.value).toBe('Half a reply');
  expect(replyTarget()).toBe('b');
  expect(bottomReplyTarget()).toBe('c');

  fireEvent.click(screen.getByText('Close reply'));
  expect(screen.queryByLabelText('Reply')).toBeNull();
  expect(state.messages.bottomReplyOpenOn('b')).toBe(false);
  expect(bottomReplyTarget()).toBe('c');
});

it('keeps the older reply open when the reader also replies to the new mail', () => {
  const read = [message('a'), message('b')];
  const { setSnapshot, state } = renderThread(thread(read));
  state.messages.setBottomReplyOpen(true);
  const older = screen.getByLabelText<HTMLTextAreaElement>('Reply');
  older.value = 'Half a reply';

  setSnapshot(thread([...read, message('c', { is_read: false })]));
  state.messages.setBottomReplyOpen(true);
  const replies = screen.getAllByLabelText<HTMLTextAreaElement>('Reply');
  expect(replies).toHaveLength(2);
  expect(replies[0]).toBe(older);
  expect(older.value).toBe('Half a reply');
  expect(
    [...document.querySelectorAll<HTMLElement>('[data-reply-to]')].map(
      (reply) => reply.dataset.replyTo
    )
  ).toEqual(['b', 'c']);
});

it('closes the reply when another thread starts loading in its place', () => {
  const read = [message('a'), message('b')];
  const { setSnapshot, state } = renderThread(thread(read));
  state.messages.setBottomReplyOpen(true);
  expect(screen.getByLabelText('Reply')).toBeTruthy();

  setSnapshot(undefined);
  // What the reply area does when the thread changes.
  state.messages.setBottomReplyOpen(false);
  setSnapshot(thread(read));
  expect(screen.queryByLabelText('Reply')).toBeNull();
  expect(state.messages.bottomReplyOpenOn('b')).toBe(false);
});
