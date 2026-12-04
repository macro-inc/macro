import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import { createComposeContext } from '../tests/capabilities';
import { mountReplyComposer } from '../tests/reply';

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

// A saved reply: on desktop it takes the keyboard only because its load was
// retried; a touch reply would take it as it mounts.
function mountRetriedReply(device: 'desktop' | 'touch' = 'desktop') {
  const context = createComposeContext();
  const [locked, setLocked] = createSignal(true);
  context.delivery.sendLocked = () => locked();
  const reply = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
    retriedLoad: true,
    focusAfterReplyRequest: () => device === 'desktop',
  });
  const focus = vi.spyOn(reply.editor, 'focus');
  return { reply, focus, allowEditing: () => setLocked(false) };
}

it.each(['desktop', 'touch'] as const)(
  'focuses a %s reply whose load was retried once it can be edited',
  async (device) => {
    vi.useFakeTimers();
    const { reply, focus, allowEditing } = mountRetriedReply(device);

    await vi.advanceTimersByTimeAsync(500);
    expect(focus).not.toHaveBeenCalled();

    allowEditing();
    await vi.advanceTimersByTimeAsync(500);
    expect(focus).toHaveBeenCalledOnce();
    reply.dispose();
  }
);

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

it('drops the retried focus when the user moves during its layout delay', async () => {
  vi.useFakeTimers();
  const { reply, focus, allowEditing } = mountRetriedReply();
  const elsewhere = document.createElement('input');
  document.body.append(elsewhere);

  allowEditing();
  await vi.advanceTimersByTimeAsync(50);
  elsewhere.focus();
  await vi.advanceTimersByTimeAsync(500);
  expect(focus).not.toHaveBeenCalled();
  expect(document.activeElement).toBe(elsewhere);
  reply.dispose();
});

it('still focuses a retried reply after a focus trap refocuses the leaving skeleton', async () => {
  vi.useFakeTimers();
  const { reply, focus, allowEditing } = mountRetriedReply('touch');

  // The phone reply's dialog trap puts focus back on the loading skeleton as
  // the view removes it, which leaves the keyboard on the page body.
  const skeleton = document.createElement('div');
  skeleton.tabIndex = -1;
  document.body.append(skeleton);
  skeleton.focus();
  expect(document.activeElement).toBe(skeleton);
  skeleton.remove();
  expect(document.activeElement).toBe(document.body);

  allowEditing();
  await vi.advanceTimersByTimeAsync(500);
  expect(focus).toHaveBeenCalledOnce();
  reply.dispose();
});
