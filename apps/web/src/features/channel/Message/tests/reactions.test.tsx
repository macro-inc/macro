/**
 * @vitest-environment jsdom
 */

import type { MessageData } from '@core/messages/types';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { formatReactorNames } from '../ReactionChip';
import { Reactions } from '../Reactions';
import { Root } from '../Root';

vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'user-1',
}));

vi.mock('@core/user', () => ({
  idToDisplayName: (id: string) => id.replace('macro|', ''),
}));

const baseMessage: MessageData = {
  id: 'message-1',
  content: 'hello',
  sender_id: 'user-2',
  created_at: '2026-02-25T00:00:00.000Z',
  updated_at: '2026-02-25T00:00:00.000Z',
  attachments: [],
  reactions: [],
};

/** Browser APIs jsdom lacks that hover cards and pointer checks read. */
function stubPointerApis() {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  vi.stubGlobal(
    'PointerEvent',
    class extends MouseEvent {
      readonly pointerType: string;
      constructor(type: string, init: PointerEventInit = {}) {
        super(type, init);
        this.pointerType = init.pointerType ?? '';
      }
    }
  );
}

function reactionRow(reactions: MessageData['reactions'], onReact = vi.fn()) {
  const { container } = render(() => (
    <Root message={{ ...baseMessage, reactions }} actions={{ onReact }}>
      <Reactions />
    </Root>
  ));
  const message = container.querySelector('[data-message]');
  const row = container.querySelector('[data-message-reactions-row]');
  if (!(message instanceof HTMLElement && row instanceof HTMLElement)) {
    throw new Error('No reactions row');
  }
  return { message, row };
}

/** Whether resting a mouse on the chip opens its hover card. */
function hoverCardOpens(emoji: string) {
  const trigger = screen
    .getAllByRole('button', { name: new RegExp(emoji, 'u') })
    .find((el) => el.hasAttribute('data-message-reaction-chip'))?.parentElement;
  if (!trigger) throw new Error(`No ${emoji} chip`);
  fireEvent.pointerEnter(trigger, { pointerType: 'mouse' });
  vi.advanceTimersByTime(1000);
  return trigger.hasAttribute('data-expanded');
}

describe('Reactions', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it('does not render row when there are no reactions', () => {
    const { container } = render(() => (
      <Root
        message={{
          ...baseMessage,
          reactions: [],
        }}
        actions={{
          onReact: () => undefined,
        }}
      >
        <Reactions />
      </Root>
    ));

    expect(container.querySelector('[data-message-reactions-row]')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Add reaction' })).toBeNull();
  });

  it('marks only the current user’s reactions as pressed and updates with membership', () => {
    const [reactions, setReactions] = createSignal([
      { emoji: '❤️', users: ['user-1', 'user-2'] },
      { emoji: '👍', users: ['user-3'] },
    ]);
    render(() => (
      <Root
        message={{
          ...baseMessage,
          reactions: reactions(),
        }}
        actions={{
          onReact: () => undefined,
        }}
      >
        <Reactions />
      </Root>
    ));

    const heart = screen.getByRole('button', { name: /❤️/u, pressed: true });
    const thumb = screen.getByRole('button', { name: /👍/u, pressed: false });

    expect(heart.hasAttribute('data-user-reacted')).toBe(true);
    expect(thumb.hasAttribute('data-user-reacted')).toBe(false);

    setReactions([
      { emoji: '❤️', users: ['user-2'] },
      { emoji: '👍', users: ['user-3', 'user-1'] },
    ]);

    expect(
      screen
        .getByRole('button', { name: /❤️/u, pressed: false })
        .hasAttribute('data-user-reacted')
    ).toBe(false);
    expect(
      screen
        .getByRole('button', { name: /👍/u, pressed: true })
        .hasAttribute('data-user-reacted')
    ).toBe(true);
  });

  it('calls onReact with chip emoji when a reaction chip is clicked', async () => {
    const user = userEvent.setup({ skipHover: true });
    const onReact = vi.fn();

    render(() => (
      <Root
        message={{
          ...baseMessage,
          reactions: [{ emoji: '😂', users: ['user-3'] }],
        }}
        actions={{
          onReact,
        }}
      >
        <Reactions />
      </Root>
    ));

    const chip = screen
      .getAllByRole('button', { name: /😂/u })
      .find((el) => el.hasAttribute('data-message-reaction-chip'))!;
    await user.click(chip);

    expect(onReact).toHaveBeenCalledTimes(1);
    expect(onReact.mock.calls[0]?.[0]?.message?.id).toBe('message-1');
    expect(onReact.mock.calls[0]?.[0]?.emoji).toBe('😂');
  });

  it('renders the same row before and after a mouse mounts its controls', () => {
    stubPointerApis();
    vi.useFakeTimers();
    const { message, row } = reactionRow([
      { emoji: '❤️', users: ['user-1', 'user-2'] },
      { emoji: '👍', users: ['user-3'] },
    ]);
    // Elements, attributes in any order, and text. Portals leave empty hidden
    // or display: contents placeholders, which lay out nothing.
    const structure = (element: Element): string =>
      [...element.children]
        .filter(
          (child) =>
            child.childNodes.length > 0 ||
            !(child.hasAttribute('hidden') || child.className === 'contents')
        )
        .map((child) => {
          const attributes = [...child.attributes]
            .map((attribute) => `${attribute.name}=${attribute.value}`)
            .sort()
            .join(' ');
          const inner =
            child.children.length > 0 ? structure(child) : child.textContent;
          return `<${child.tagName} ${attributes}>${inner}</>`;
        })
        .join('');

    const before = structure(row);
    // The mouse enters the message before it can reach a chip.
    fireEvent.pointerEnter(message, { pointerType: 'mouse', buttons: 0 });

    expect(structure(row)).toBe(before);
    expect(hoverCardOpens('👍')).toBe(true);
  });

  it('keeps the chip a touch lands on, so the tap still reacts', () => {
    stubPointerApis();
    vi.useFakeTimers();
    const onReact = vi.fn();
    const { message } = reactionRow(
      [{ emoji: '👍', users: ['user-3'] }],
      onReact
    );
    const chip = screen.getByRole('button', { name: /👍/u });

    fireEvent.pointerEnter(message, { pointerType: 'touch', buttons: 1 });
    fireEvent.click(chip);

    expect(chip.isConnected).toBe(true);
    expect(onReact).toHaveBeenCalledTimes(1);
    expect(hoverCardOpens('👍')).toBe(false);
  });

  it('mounts the controls for keyboard focus after a press on the row', () => {
    stubPointerApis();
    vi.useFakeTimers();
    const onReact = vi.fn();
    reactionRow([{ emoji: '👍', users: ['user-3'] }], onReact);
    const chip = screen.getByRole('button', { name: /👍/u });

    // The chip handles its click without letting it reach the row.
    fireEvent.pointerDown(chip, { pointerType: 'mouse' });
    chip.focus();
    fireEvent.click(chip);
    expect(onReact).toHaveBeenCalledTimes(1);
    expect(chip.isConnected).toBe(true);

    vi.advanceTimersByTime(5000);
    chip.blur();
    screen.getByRole('button', { name: 'Add reaction' }).focus();

    expect(hoverCardOpens('👍')).toBe(true);
  });

  it('keeps keyboard focus where it was when the controls mount', async () => {
    const user = userEvent.setup({ skipHover: true });
    render(() => (
      <Root
        message={{
          ...baseMessage,
          reactions: [
            { emoji: '❤️', users: ['user-2'] },
            { emoji: '👍', users: ['user-3'] },
          ],
        }}
        actions={{ onReact: () => undefined }}
      >
        <Reactions />
      </Root>
    ));

    await user.tab();
    await user.tab();
    expect(document.activeElement?.getAttribute('data-emoji')).toBe('❤️');
    await user.tab();
    await user.tab();
    expect(document.activeElement?.getAttribute('data-emoji')).toBe('👍');
    await user.tab();
    expect(document.activeElement).toBe(
      screen.getByRole('button', { name: 'Add reaction' })
    );
  });

  it('opens the emoji picker from Add reaction before anything hovered the row', async () => {
    stubPointerApis();
    const user = userEvent.setup({ skipHover: true });
    const onReact = vi.fn();
    render(() => (
      <Root
        message={{
          ...baseMessage,
          reactions: [{ emoji: '❤️', users: ['user-2'] }],
        }}
        actions={{ onReact }}
      >
        <Reactions />
      </Root>
    ));

    await user.click(screen.getByRole('button', { name: 'Add reaction' }));

    expect(
      await screen.findByRole('searchbox', { name: 'Search emojis' })
    ).toBeTruthy();
    expect(onReact).not.toHaveBeenCalled();
  });
});

describe('formatReactorNames', () => {
  it('names reactors outside Macro by their given name', () => {
    expect(
      formatReactorNames(
        ['user-1', 'external-reactor:1', 'external-reactor:2'],
        'user-1',
        { 'external-reactor:1': 'Ana' }
      )
    ).toBe('You, Ana, and 1 other person');
  });

  it('returns empty string for empty input', () => {
    expect(formatReactorNames([], 'user-1')).toBe('');
  });

  it('shows "You" when only the current user reacted', () => {
    expect(formatReactorNames(['user-1'], 'user-1')).toBe('You');
  });

  it('shows the display name for a single other user', () => {
    expect(formatReactorNames(['macro|alice@test.com'], 'user-1')).toBe(
      'alice@test.com'
    );
  });

  it('joins two users with "and"', () => {
    expect(
      formatReactorNames(['user-1', 'macro|alice@test.com'], 'user-1')
    ).toBe('You and alice@test.com');
  });

  it('uses Oxford comma for three or more users', () => {
    expect(
      formatReactorNames(
        ['user-1', 'macro|alice@test.com', 'macro|bob@test.com'],
        'user-1'
      )
    ).toBe('You, alice@test.com, and bob@test.com');
  });

  it('handles no current user match', () => {
    expect(
      formatReactorNames(
        ['macro|alice@test.com', 'macro|bob@test.com'],
        'other-user'
      )
    ).toBe('alice@test.com and bob@test.com');
  });

  it('counts reactors outside Macro instead of naming them', () => {
    expect(
      formatReactorNames(
        ['whatsapp-reactor:1', 'user-1', 'whatsapp-reactor:2'],
        'user-1'
      )
    ).toBe('You and 2 other people');
    expect(formatReactorNames(['whatsapp-reactor:1'], 'user-1')).toBe(
      '1 other person'
    );
  });

  it('puts current user first regardless of input order', () => {
    expect(
      formatReactorNames(['macro|alice@test.com', 'user-1'], 'user-1')
    ).toBe('You and alice@test.com');

    expect(
      formatReactorNames(
        ['macro|alice@test.com', 'macro|bob@test.com', 'user-1'],
        'user-1'
      )
    ).toBe('You, alice@test.com, and bob@test.com');
  });
});
