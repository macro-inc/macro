/**
 * @vitest-environment jsdom
 */

import type { MessageActions, MessageData } from '@core/messages/types';
import { fireEvent, render, waitFor } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ActionMenu } from '../ActionMenu';
import { Root } from '../Root';

const message: MessageData = {
  id: 'message-1',
  content: 'hello there',
  sender_id: 'user-1',
  created_at: '2026-02-25T00:00:00.000Z',
  updated_at: '2026-02-25T00:00:00.000Z',
  attachments: [],
  reactions: [],
};

const BUTTON_WIDTH = 30;
const TIME_WIDTH = 60;

class ImmediateResizeObserver implements ResizeObserver {
  constructor(private callback: ResizeObserverCallback) {}
  observe() {
    this.callback([], this);
  }
  unobserve() {}
  disconnect() {}
}

let scrollWidthDescriptor: PropertyDescriptor | undefined;

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', ImmediateResizeObserver);
  scrollWidthDescriptor = Object.getOwnPropertyDescriptor(
    HTMLElement.prototype,
    'scrollWidth'
  );
  Object.defineProperty(HTMLElement.prototype, 'scrollWidth', {
    configurable: true,
    get(this: HTMLElement) {
      if (this.getAttribute('role') !== 'toolbar') return 0;
      return (
        this.querySelectorAll('button').length * BUTTON_WIDTH +
        this.querySelectorAll('time').length * TIME_WIDTH
      );
    },
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  if (scrollWidthDescriptor) {
    Object.defineProperty(
      HTMLElement.prototype,
      'scrollWidth',
      scrollWidthDescriptor
    );
  }
});

const actions: MessageActions = {
  onReact: vi.fn(),
  onCreateTask: vi.fn(),
  onChat: vi.fn(),
  onReply: vi.fn(),
  onCopyLink: vi.fn(),
  onCopyMessageText: vi.fn(),
  onEdit: vi.fn(),
  onDelete: vi.fn(),
};

async function renderMenu(paneWidth: number) {
  const view = render(() => (
    <div data-channel-scroll>
      <Root message={message} actions={actions}>
        <ActionMenu showTimestamp />
      </Root>
    </div>
  ));
  const pane = view.container.querySelector<HTMLElement>(
    '[data-channel-scroll]'
  )!;
  Object.defineProperty(pane, 'clientWidth', {
    configurable: true,
    value: paneWidth,
  });
  fireEvent.pointerEnter(view.container.querySelector('[data-message]')!);
  const has = (action: string) =>
    view.container.querySelector(`[data-message-action="${action}"]`) !== null;
  await waitFor(() => expect(has('reply')).toBe(true));
  await Promise.resolve();
  const count = (action: string) =>
    view.container.querySelectorAll(`[data-message-action="${action}"]`).length;
  const hasTime = () => view.container.querySelector('time') !== null;
  return { ...view, has, count, hasTime };
}

describe('message hover menu on a narrow pane', () => {
  it('keeps every action on the toolbar when it fits', async () => {
    const { has, count, hasTime } = await renderMenu(600);

    expect(has('more')).toBe(false);
    expect(has('edit')).toBe(true);
    expect(has('delete')).toBe(true);
    expect(has('copy-link')).toBe(true);
    expect(count('react-quick')).toBe(3);
    expect(hasTime()).toBe(true);
  });

  it('moves copy, edit and delete behind the more menu first', async () => {
    const { has, count, hasTime } = await renderMenu(350);

    expect(has('more')).toBe(true);
    expect(has('edit')).toBe(false);
    expect(has('delete')).toBe(false);
    expect(has('copy-link')).toBe(false);
    expect(has('copy-message-text')).toBe(false);
    expect(has('create-task')).toBe(true);
    expect(has('chat')).toBe(true);
    expect(has('reply')).toBe(true);
    expect(count('react-quick')).toBe(3);
    expect(hasTime()).toBe(true);
  });

  it('then moves task and chat, keeping reply, reactions and the time', async () => {
    const { has, count, hasTime } = await renderMenu(270);

    expect(has('more')).toBe(true);
    expect(has('create-task')).toBe(false);
    expect(has('chat')).toBe(false);
    expect(has('reply')).toBe(true);
    expect(count('react-quick')).toBe(3);
    expect(hasTime()).toBe(true);
  });

  it('then trims quick reactions to one', async () => {
    const { has, count, hasTime } = await renderMenu(220);

    expect(has('reply')).toBe(true);
    expect(count('react-quick')).toBe(1);
    expect(hasTime()).toBe(true);
  });

  it('drops the time last', async () => {
    const { has, count, hasTime } = await renderMenu(170);

    expect(has('reply')).toBe(true);
    expect(has('more')).toBe(true);
    expect(count('react-quick')).toBe(1);
    expect(hasTime()).toBe(false);
  });
});
