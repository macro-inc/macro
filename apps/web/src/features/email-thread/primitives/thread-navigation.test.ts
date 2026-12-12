import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type {
  EmailThreadHost,
  EmailThreadListNavigation,
} from '../context/email-thread-context';
import type { EmailThreadKeyboardHandlers } from '../core/thread-keyboard';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { createEmailThreadState } from './email-thread-state';
import { createThreadNavigation } from './thread-navigation';

afterEach(() => {
  if (vi.isFakeTimers()) vi.clearAllTimers();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('replies to the latest or selected message, and Enter replies all to the latest', () => {
  const state = navigationWithList(['first', 'last']);
  const handlers = state.handlers();
  try {
    expect(handlers?.replyToFocusedMessage()).toBe(true);
    expect(state.context.replyRequest.messageId()).toBe('last');
    expect(state.context.replyRequest.replyType()).toBe('reply');
    expect(handlers?.activate()).toBe(true);
    expect(state.context.replyRequest.messageId()).toBe('last');
    expect(state.context.replyRequest.replyType()).toBe('reply-all');
    state.context.messages.setFocused('first');
    expect(handlers?.replyToFocusedMessage()).toBe(true);
    expect(state.context.replyRequest.messageId()).toBe('first');
    expect(state.context.messages.replyingToMessageId()).toBe('first');
    state.setSnapshot(thread([]));
    expect(handlers?.replyToFocusedMessage()).toBe(false);
  } finally {
    state.dispose();
  }
});

/** A button in the thread, or an image an email body opens on Enter. */
function focusableControl(kind: 'button' | 'body image', parent: HTMLElement) {
  if (kind === 'button') {
    const button = document.createElement('button');
    button.textContent = 'Message details';
    parent.append(button);
    return button;
  }
  const host = document.createElement('div');
  parent.append(host);
  const image = document.createElement('img');
  image.setAttribute('role', 'button');
  image.tabIndex = 0;
  host.attachShadow({ mode: 'open' }).append(image);
  return image;
}

it.each(['button', 'body image'] as const)(
  'leaves Enter to a focused %s and still activates the thread container',
  (kind) => {
    const state = navigationWithList(['last']);
    const handlers = state.handlers();
    const container = state.container;
    const control = focusableControl(kind, container);

    try {
      control.focus();
      expect(handlers?.activate()).toBe(false);
      expect(state.context.replyRequest.messageId()).toBeUndefined();

      container.focus();
      expect(handlers?.activate()).toBe(true);
      expect(state.context.replyRequest.messageId()).toBe('last');
      expect(state.context.replyRequest.replyType()).toBe('reply-all');
    } finally {
      state.dispose();
    }
  }
);

function navigationWithList(
  ids: string[],
  listNavigation?: EmailThreadListNavigation
) {
  vi.useFakeTimers();
  vi.stubGlobal('CSS', { escape: (value: string) => value });
  const container = document.createElement('div');
  container.tabIndex = 0;
  container.scrollBy = vi.fn();
  for (const id of ids) {
    const card = document.createElement('div');
    card.dataset.messageBodyId = id;
    container.append(card);
  }
  document.body.append(container);
  let handlers: EmailThreadKeyboardHandlers | undefined;
  const state = createRoot((dispose) => {
    const [snapshot, setSnapshot] = createSignal(
      thread(
        ids.map((id, index) =>
          message(id, {
            internal_date_ts: `2026-09-01T10:00:${String(index).padStart(2, '0')}Z`,
          })
        )
      )
    );
    const threadContext = createThreadContext({ thread: snapshot });
    const host: EmailThreadHost = {
      focusContainer: () => container.focus({ preventScroll: true }),
      registerKeyboard: (registered: EmailThreadKeyboardHandlers) => {
        handlers = registered;
      },
      listNavigation,
    };
    const context = createEmailThreadState(threadContext, host);
    const navigation = createThreadNavigation(
      { threadId: () => 'thread' },
      context,
      threadContext,
      host
    );
    context.registerMessagesList(container);
    return { context, navigation, setSnapshot, dispose };
  });
  return {
    ...state,
    container,
    handlers: () => handlers,
    dispose() {
      state.dispose();
      container.remove();
    },
  };
}

it('delegates keyboard mark done to host list navigation', () => {
  const markDone = vi.fn();
  const state = navigationWithList(['last'], {
    canPrevious: () => false,
    canNext: () => false,
    previous: vi.fn(),
    next: vi.fn(),
    markDone,
  });

  try {
    expect(state.handlers()?.markDone()).toBe(true);
    expect(markDone).toHaveBeenCalledOnce();
  } finally {
    state.dispose();
  }
});

it.each([
  ['next', 'button'],
  ['previous', 'button'],
  ['next', 'body image'],
] as const)(
  '%s-message navigation takes focus from the old %s before Enter expands the selected message',
  (direction, kind) => {
    const state = navigationWithList(['first', 'middle', 'last']);
    const control = focusableControl(kind, state.container);
    try {
      state.context.messages.setFocused(
        direction === 'next' ? 'first' : 'last'
      );
      control.focus();
      const handlers = state.handlers();
      const moved =
        direction === 'next'
          ? handlers?.navigateToNextMessage()
          : handlers?.navigateToPreviousMessage();
      expect(moved).toBe(true);
      expect(document.activeElement).toBe(state.container);
      expect(state.context.messages.focusedId()).toBe('middle');
      expect(handlers?.activate()).toBe(true);
      expect(state.context.messages.expandedBodyIds.middle).toBe(true);
      expect(state.context.replyRequest.messageId()).toBeUndefined();
    } finally {
      state.dispose();
    }
  }
);

const key = (name: string) => new KeyboardEvent('keydown', { key: name });

/** A reply open under `b`, before newer mail `c` arrived below it. */
function replyUnderOwnCard() {
  const state = navigationWithList(['a', 'b']);
  const editor = document.createElement('div');
  editor.setAttribute('contenteditable', 'true');
  editor.tabIndex = 0;
  state.container.querySelector('[data-message-body-id="b"]')?.append(editor);
  const newer = document.createElement('div');
  newer.dataset.messageBodyId = 'c';
  state.container.append(newer);
  state.context.messages.setBottomReplyOpen(true);
  state.setSnapshot(
    thread([message('a'), message('b'), message('c', { is_read: false })])
  );
  return { state, editor };
}

it('stops arrows at a reply under its own card after newer mail arrives', () => {
  const { state, editor } = replyUnderOwnCard();
  try {
    const handlers = state.handlers();

    state.context.messages.setFocused('b');
    expect(handlers?.navigateToNextMessage(key('ArrowDown'))).toBe(true);
    expect(document.activeElement).toBe(editor);

    expect(handlers?.navigateToNextMessage(key('ArrowDown'))).toBe(true);
    expect(state.context.messages.focusedId()).toBe('c');

    expect(handlers?.navigateToPreviousMessage(key('ArrowUp'))).toBe(true);
    expect(document.activeElement).toBe(editor);
  } finally {
    state.dispose();
  }
});

// When this fails, N or P puts the text cursor in the reply and the next
// letter types into it.
it('steps N and P over a reply under its own card', () => {
  const { state, editor } = replyUnderOwnCard();
  try {
    const handlers = state.handlers();

    state.context.messages.setFocused('b');
    expect(handlers?.navigateToNextMessage(key('n'))).toBe(true);
    expect(state.context.messages.focusedId()).toBe('c');
    expect(document.activeElement).not.toBe(editor);

    expect(handlers?.navigateToPreviousMessage(key('p'))).toBe(true);
    expect(state.context.messages.focusedId()).toBe('b');
    expect(document.activeElement).not.toBe(editor);
  } finally {
    state.dispose();
  }
});

it('retains Enter activation of the focused hidden-message button', () => {
  const state = navigationWithList([
    'first',
    'second',
    'third',
    'fourth',
    'fifth',
    'last',
  ]);
  const button = document.createElement('button');
  button.dataset.hiddenMessages = '';
  state.container.append(button);
  try {
    button.focus();
    state.context.messages.setHiddenChipFocused(true);
    expect(state.handlers()?.activate()).toBe(true);
    expect(state.navigation.showMiddleMessages()).toBe(true);
    expect(state.context.messages.focusedId()).toBe('second');
    expect(state.context.replyRequest.messageId()).toBeUndefined();
  } finally {
    state.dispose();
  }
});

it('o toggles the focused message open and closed, defaulting to the latest', () => {
  const state = navigationWithList(['first', 'last']);
  const handlers = state.handlers();
  const expanded = (id: string) => state.context.messages.expandedBodyIds[id];
  try {
    // The latest message starts open, so 'o' with nothing focused closes it.
    expect(handlers?.expandFocusedMessage()).toBe(true);
    expect(expanded('last')).toBe(false);

    state.context.messages.setFocused('first');
    expect(handlers?.expandFocusedMessage()).toBe(true);
    expect(expanded('first')).toBe(true);
    expect(handlers?.expandFocusedMessage()).toBe(true);
    expect(expanded('first')).toBe(false);

    state.setSnapshot(thread([]));
    expect(handlers?.expandFocusedMessage()).toBe(false);
  } finally {
    state.dispose();
  }
});

it('shift+o opens every message, including the collapsed middle run', () => {
  const ids = ['a', 'b', 'c', 'd', 'e'];
  const state = navigationWithList(ids);
  try {
    expect(state.navigation.showMiddleMessages()).toBe(false);
    expect(state.handlers()?.expandAllMessages()).toBe(true);
    expect(state.navigation.showMiddleMessages()).toBe(true);
    for (const id of ids) {
      expect(state.context.messages.expandedBodyIds[id]).toBe(true);
    }
  } finally {
    state.dispose();
  }
});
