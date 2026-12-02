import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX, Show } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { EmailThreadStateProvider } from '../context/email-thread-state-context';
import { EmailThreadViewProvider } from '../context/email-thread-view-context';
import type { EmailThread } from '../core/email-thread';
import { createEmailThreadState } from '../primitives/email-thread-state';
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
vi.mock('./message-container', () => ({
  MessageContainer: (props: { message: EmailMessage; isExpanded: boolean }) => (
    <article
      data-message={props.message.db_id}
      data-expanded={String(props.isExpanded)}
    />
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

function renderList(initial: EmailThread) {
  const [snapshot, setSnapshot] = createSignal<EmailThread | undefined>(
    initial
  );
  const threadContext = createThreadContext({ thread: snapshot });
  render(() => {
    const state = createEmailThreadState(threadContext);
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
  return setSnapshot;
}

/** Each shown card as `id` (expanded) or `id…` (a collapsed preview). */
function shownCards() {
  return [...document.querySelectorAll<HTMLElement>('[data-message]')].map(
    (card) =>
      card.dataset.expanded === 'true'
        ? card.dataset.message
        : `${card.dataset.message}…`
  );
}

const READ = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => message(id));

it('keeps the cards the reader sees when new mail arrives in the open thread', () => {
  const setSnapshot = renderList(thread(READ));
  expect(shownCards()).toEqual(['a…', 'e…', 'f']);
  expect(screen.getByText('Show 3 hidden messages')).toBeTruthy();

  setSnapshot(thread([...READ, message('g', { is_read: false })]));
  expect(shownCards()).toEqual(['a…', 'e…', 'f', 'g']);
  expect(screen.getByText('Show 3 hidden messages')).toBeTruthy();

  // A reply the reader sends, then more mail, keeps every arrival open too.
  const withG = [...READ, message('g', { is_read: false })];
  setSnapshot(thread([...withG, message('sent')]));
  setSnapshot(
    thread([...withG, message('sent'), message('h', { is_read: false })])
  );
  expect(shownCards()).toEqual(['a…', 'e…', 'f', 'g', 'sent', 'h']);
});

it('keeps an out-of-date cached copy in place and opens the mail it was missing', () => {
  const setSnapshot = renderList(thread(READ));
  // The network answer brings three messages that opening the thread has
  // already marked read.
  setSnapshot(thread([...READ, message('g'), message('h'), message('i')]));
  expect(shownCards()).toEqual(['a…', 'e…', 'f', 'g', 'h', 'i']);
  expect(screen.getByText('Show 3 hidden messages')).toBeTruthy();
});

it('keeps new mail out of the hidden run when a message the thread opened with is deleted', () => {
  const setSnapshot = renderList(thread(READ));
  const arrived = [message('g', { is_read: false }), message('h')];
  setSnapshot(thread([...READ, ...arrived]));
  expect(shownCards()).toEqual(['a…', 'e…', 'f', 'g', 'h']);

  setSnapshot(thread([...READ.slice(0, 5), ...arrived]));
  expect(shownCards()).toEqual(['a…', 'd…', 'e…', 'g', 'h']);
  expect(screen.getByText('Show 2 hidden messages')).toBeTruthy();
});

it('opens a thread afresh after another thread started loading in its place', () => {
  const setSnapshot = renderList(thread(READ));
  setSnapshot(thread([...READ, message('g')]));
  expect(shownCards()).toEqual(['a…', 'e…', 'f', 'g']);

  setSnapshot(undefined);
  setSnapshot(thread([...READ, message('g'), message('h')]));
  expect(shownCards()).toEqual(['a…', 'g…', 'h']);
  expect(screen.getByText('Show 5 hidden messages')).toBeTruthy();
});

it('folds the thread again after Mark unread and then Mark read', () => {
  const setSnapshot = renderList(thread(READ));
  const unread = READ.map((m) => ({ ...m, is_read: false }));
  setSnapshot(thread(unread));
  expect(shownCards()).toEqual(['a', 'b', 'c', 'd', 'e', 'f']);

  setSnapshot(thread(READ));
  expect(shownCards()).toEqual(['a…', 'e…', 'f']);
  expect(screen.getByText('Show 3 hidden messages')).toBeTruthy();
});

it('keeps new mail open when opening the thread marks it read', () => {
  const unread = ['g', 'h', 'i'].map((id) => message(id, { is_read: false }));
  const setSnapshot = renderList(thread([...READ, ...unread]));
  const opened = ['a…', 'b…', 'c…', 'd…', 'e…', 'f…', 'g', 'h', 'i'];
  expect(shownCards()).toEqual(opened);

  setSnapshot(thread([...READ, ...['g', 'h', 'i'].map((id) => message(id))]));
  expect(shownCards()).toEqual(opened);
  expect(screen.queryByText(/hidden message/)).toBeNull();
});

it('folds a thread opened afterwards from its own newest message', () => {
  const setSnapshot = renderList(thread(READ));
  setSnapshot(thread([...READ, message('g')]));
  expect(shownCards()).toEqual(['a…', 'e…', 'f', 'g']);

  setSnapshot(
    thread(
      ['p', 'q', 'r', 's', 't'].map((id) => message(id)),
      { db_id: 'other' }
    )
  );
  expect(shownCards()).toEqual(['p…', 's…', 't']);
  expect(screen.getByText('Show 2 hidden messages')).toBeTruthy();
});
