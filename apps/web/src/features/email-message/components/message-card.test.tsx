import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { Portal } from 'solid-js/web';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { MessageCard } from './message-card';

class StubResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', StubResizeObserver);
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function renderCollapsedCard() {
  const onActivate = vi.fn();
  render(() => (
    <MessageCard
      messageId="message"
      isSelected={false}
      allowHover={false}
      isTouch={false}
      onActivate={onActivate}
    >
      <p>Can we meet Thursday?</p>
      <div data-message-reply="">
        <div role="textbox" aria-label="Reply" tabIndex={0} />
        <Portal>
          <div role="option" aria-selected="false" tabIndex={-1}>
            sam@example.com
          </div>
        </Portal>
      </div>
    </MessageCard>
  ));
  return { onActivate, reply: screen.getByRole('textbox', { name: 'Reply' }) };
}

// When this fails, a click in the reply under a collapsed message expands the
// message instead of only putting the cursor in the reply.
it('expands a collapsed message from its row, not from a click in its reply', () => {
  const { onActivate, reply } = renderCollapsedCard();
  fireEvent.click(reply);
  expect(onActivate).not.toHaveBeenCalled();

  fireEvent.click(screen.getByText('Can we meet Thursday?'));
  expect(onActivate).toHaveBeenCalledOnce();
});

// When this fails, Enter typed in the reply under a collapsed message expands
// the message and the new line never reaches the reply.
it('leaves Enter in the reply of a collapsed message to the reply', () => {
  const { onActivate, reply } = renderCollapsedCard();
  const typed = fireEvent.keyDown(reply, { key: 'Enter' });
  expect(typed).toBe(true);
  expect(onActivate).not.toHaveBeenCalled();

  const card = reply.closest<HTMLElement>('[data-message-body-id]');
  if (!card) throw new Error('no card');
  fireEvent.keyDown(card, { key: 'Enter' });
  expect(onActivate).toHaveBeenCalledOnce();
});

// When this fails, picking an address in the reply's From menu, or pressing
// Enter on it, under a collapsed message expands the message.
it('leaves clicks and Enter in a menu the reply opened to the menu', () => {
  const { onActivate } = renderCollapsedCard();
  const option = screen.getByRole('option', { name: 'sam@example.com' });
  expect(option.closest('[data-message-body-id]')).toBeNull();
  fireEvent.click(option);
  expect(fireEvent.keyDown(option, { key: 'Enter' })).toBe(true);
  expect(onActivate).not.toHaveBeenCalled();
});
