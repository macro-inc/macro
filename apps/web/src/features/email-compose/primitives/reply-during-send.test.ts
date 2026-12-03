import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import type { ReplyType } from '../core/reply-type';
import { createComposeContext } from '../tests/capabilities';
import { mountReplyComposer } from '../tests/reply';
import type { ReplyComposerOptions } from './reply-composer';

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

/** A reply sent from its box's Send button, which the outbox takes until `settle`. */
async function sendingReply() {
  vi.useFakeTimers();
  const context = createComposeContext();
  context.accounts.inboxes = () => [
    {
      id: 'inbox',
      email_address: 'me@example.com',
      provider: 'GMAIL',
      settings: {},
    },
  ];
  let settle: (accepted: boolean) => void = () => {};
  const sendMessage = vi.fn(
    () =>
      new Promise<{
        sendAttemptId: string;
        persistence: 'queued';
        draftId: string;
        threadId: string;
        inboxId: string;
      }>((resolve, reject) => {
        settle = (accepted) =>
          accepted
            ? resolve({
                sendAttemptId: 'attempt',
                persistence: 'queued',
                draftId: 'draft',
                threadId: 'thread',
                inboxId: 'inbox',
              })
            : reject(new Error('The outbox refused it'));
      })
  );
  context.delivery.sendMessage = sendMessage;

  const box = document.createElement('div');
  const sendButton = document.createElement('button');
  box.append(sendButton);
  const answered = document.createElement('div');
  answered.tabIndex = 0;
  document.body.append(answered, box);
  const exitToThread = vi.fn((_target: 'last' | 'selected' | 'replied') => {
    answered.focus();
    return true;
  });

  const [request, setRequest] = createSignal<ReplyType>();
  const sideEffectOnSend =
    vi.fn<NonNullable<ReplyComposerOptions['sideEffectOnSend']>>();
  const reply = mountReplyComposer(
    context,
    undefined,
    { sideEffectOnSend },
    {
      container: () => box,
      exitToThread,
      replyRequest: {
        replyType: request,
        clear: () => setRequest(undefined),
      },
    }
  );
  // The box takes the keyboard as it opens, once its quote is laid out.
  await vi.advanceTimersByTimeAsync(150);
  sendButton.focus();
  const editorFocus = vi.spyOn(reply.editor, 'focus');
  return {
    reply,
    answered,
    sendMessage,
    exitToThread,
    request,
    setRequest,
    sideEffectOnSend,
    editorFocus,
    settle: (accepted: boolean) => settle(accepted),
  };
}

it('hands the keyboard to the message a reply answers while it sends, and back when it is not sent', async () => {
  const state = await sendingReply();
  try {
    const sending = state.reply.sendEmail();
    await vi.waitFor(() => expect(state.sendMessage).toHaveBeenCalled());
    expect(state.exitToThread).toHaveBeenCalledWith('replied');
    expect(document.activeElement).toBe(state.answered);

    expect(state.editorFocus).not.toHaveBeenCalled();
    state.settle(false);
    await sending;
    await vi.waitFor(() => expect(state.editorFocus).toHaveBeenCalled());
  } finally {
    state.reply.dispose();
  }
});

it('gives the keyboard back to a reply that is refused before it sends', async () => {
  const state = await sendingReply();
  try {
    state.reply.edit('');
    await state.reply.sendEmail();
    expect(state.sendMessage).not.toHaveBeenCalled();
    expect(state.exitToThread).toHaveBeenCalledWith('replied');
    await vi.waitFor(() => expect(state.editorFocus).toHaveBeenCalledOnce());
  } finally {
    state.reply.dispose();
  }
});

it('leaves the keyboard where it was moved before a refused reply gives it back', async () => {
  const state = await sendingReply();
  try {
    state.reply.edit('');
    await state.reply.sendEmail();
    const elsewhere = document.createElement('input');
    document.body.append(elsewhere);
    elsewhere.focus();
    await vi.advanceTimersByTimeAsync(100);
    expect(state.editorFocus).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(elsewhere);
  } finally {
    state.reply.dispose();
  }
});

it('answers the reply being sent when a reply is asked for while it sends', async () => {
  const state = await sendingReply();
  try {
    const sending = state.reply.sendEmail();
    await vi.waitFor(() => expect(state.sendMessage).toHaveBeenCalled());
    state.setRequest('reply-all');
    expect(state.request()).toBeUndefined();

    state.settle(true);
    await sending;
    expect(state.sideEffectOnSend).toHaveBeenCalledWith(
      'draft',
      expect.objectContaining({ replyNext: 'reply-all' })
    );
    expect(document.activeElement).toBe(state.answered);
    expect(state.editorFocus).not.toHaveBeenCalled();
  } finally {
    state.reply.dispose();
  }
});
