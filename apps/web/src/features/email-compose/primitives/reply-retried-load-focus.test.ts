import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import { createComposeContext } from '../tests/capabilities';
import { mountReplyComposer } from '../tests/reply';

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

// A saved reply on desktop: it takes the keyboard only because its load was retried.
function mountRetriedReply() {
  const context = createComposeContext();
  const [locked, setLocked] = createSignal(true);
  context.delivery.sendLocked = () => locked();
  const reply = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
    retriedLoad: true,
  });
  const focus = vi.spyOn(reply.editor, 'focus');
  return { reply, focus, allowEditing: () => setLocked(false) };
}

it('focuses a reply whose load was retried once it can be edited', async () => {
  vi.useFakeTimers();
  const { reply, focus, allowEditing } = mountRetriedReply();

  await vi.advanceTimersByTimeAsync(500);
  expect(focus).not.toHaveBeenCalled();

  allowEditing();
  await vi.advanceTimersByTimeAsync(500);
  expect(focus).toHaveBeenCalledOnce();
  reply.dispose();
});

it('leaves focus the user moved before a retried reply could be edited', async () => {
  vi.useFakeTimers();
  const { reply, focus, allowEditing } = mountRetriedReply();
  const elsewhere = document.createElement('input');
  document.body.append(elsewhere);
  elsewhere.focus();

  allowEditing();
  await vi.advanceTimersByTimeAsync(500);
  expect(focus).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(elsewhere);
  reply.dispose();
});

it('stops waiting for a retried reply at the user’s next key', async () => {
  vi.useFakeTimers();
  const { reply, focus, allowEditing } = mountRetriedReply();

  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'j' }));
  allowEditing();
  await vi.advanceTimersByTimeAsync(500);
  expect(focus).not.toHaveBeenCalled();
  reply.dispose();
});
