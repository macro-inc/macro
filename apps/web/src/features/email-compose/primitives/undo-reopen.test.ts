import { $createHorizontalRuleNode } from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $getSelection,
  $isRangeSelection,
} from 'lexical';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import type { EmailDraftRestoration } from '../context/compose-capabilities';
import { decodeBase64Utf8 } from '../core/decode-base64';
import { draftEditorHtml } from '../core/draft-editor-html';
import type { EmailRecipient } from '../core/email-recipient';
import type { ReplyType } from '../core/reply-type';
import { createComposeContext } from '../tests/capabilities';
import { mountEmailComposer } from '../tests/composer';
import { createEmailEditor, setEmailEditorText } from '../tests/editor';
import { mountReplyComposer } from '../tests/reply';
import { resetScheduledNoticesForTests } from './email-send-schedule';
import {
  $selectEndOfNote,
  prepareEmailBody,
  registerToggleAppendedThread,
  TOGGLE_APPEND_EMAIL_THREAD_COMMAND,
} from './prepare-email-body';

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
  resetScheduledNoticesForTests();
});

function undoAfterSend(durable: boolean) {
  const context = createComposeContext();
  context.delivery.sendMessage = vi.fn(async () => ({
    draftId: 'draft',
    threadId: 'thread',
    inboxId: 'inbox',
  }));
  context.delivery.undoSend = vi.fn(async (input) => {
    await input.onUndone(durable ? { draftRestored: true } : undefined);
  });
  return context;
}

function pressUndo(context: ReturnType<typeof createComposeContext>) {
  const toast = vi
    .mocked(context.notices.feedback.loading)
    .mock.calls.find((call) =>
      call[1]?.actions?.some((action) => action.label === 'Undo')
    );
  toast![1]!.actions!.find((action) => action.label === 'Undo')!.onClick();
}

/** The browser's caret, not only Lexical's, sits in the editor's root. */
function browserCaretIn(root: HTMLElement) {
  const anchor = document.getSelection()?.anchorNode ?? null;
  return anchor !== null && root.contains(anchor);
}

function caretAtEnd(editor: ReturnType<typeof mountReplyComposer>['editor']) {
  return editor.getEditorState().read(() => {
    const selection = $getSelection();
    if (!$isRangeSelection(selection) || !selection.isCollapsed()) return false;
    const last = $getRoot().getLastDescendant();
    return (
      last !== null &&
      selection.anchor.key === last.getKey() &&
      selection.anchor.offset === last.getTextContentSize()
    );
  });
}

function caretAtEndOf(
  editor: ReturnType<typeof mountReplyComposer>['editor'],
  text: string
) {
  return editor.getEditorState().read(() => {
    const selection = $getSelection();
    if (!$isRangeSelection(selection) || !selection.isCollapsed()) return false;
    const node = selection.anchor.getNode();
    return (
      node.getTextContent() === text && selection.anchor.offset === text.length
    );
  });
}

// When this fails, a reply reopened by Undo on desktop waits for a click
// before the user can keep typing (r, type, Ctrl+Enter, Undo).
it.each([
  ['restored by the send queue', true],
  ['restored by Undo', false],
] as const)(
  'puts the cursor at the end of a desktop reply reopened by Undo when %s',
  async (_how, durable) => {
    vi.useFakeTimers();
    const context = undoAfterSend(durable);
    const sender = mountReplyComposer(context, undefined, {
      draft: message('draft', { is_draft: true }),
    });
    sender.edit('Undone reply');
    await sender.sendEmail();
    // Sending closes the box; Undo opens it again on the same message.
    sender.dispose();
    pressUndo(context);
    await vi.advanceTimersByTimeAsync(0);

    const reopened = mountReplyComposer(context, undefined, {
      draft: message('draft', { is_draft: true }),
    });
    const root = document.createElement('div');
    root.contentEditable = 'true';
    document.body.append(root);
    reopened.editor.setRootElement(root);
    const focus = vi.spyOn(reopened.editor, 'focus');
    try {
      await vi.advanceTimersByTimeAsync(500);

      expect(focus).toHaveBeenCalled();
      expect(caretAtEnd(reopened.editor)).toBe(true);
      expect(browserCaretIn(root)).toBe(true);
    } finally {
      reopened.dispose();
    }
  }
);

const parent = message('parent', {
  from: { name: 'Ada Lovelace', email: 'ada@example.com' },
  to: [{ email: 'me@example.com' }],
  subject: 'Numbers',
  body_html_sanitized: '<p>Original message text</p>',
});

const teammate: EmailRecipient = {
  kind: 'custom',
  id: 'teammate@example.com',
  data: {
    id: 'teammate@example.com',
    email: 'teammate@example.com',
    invalid: false,
  },
};

function forwardRequest() {
  const [replyType, setReplyType] = createSignal<ReplyType | undefined>();
  return {
    replyType,
    clear: () => setReplyType(undefined),
    click: async (next: ReplyType) => {
      setReplyType(next);
      await vi.advanceTimersByTimeAsync(0);
    },
  };
}

// When this fails, Undo on a forward shows the forwarded message written out
// in the body instead of folded as it was before Send.
it.each([
  ['restored by the send queue', true],
  ['restored by Undo', false],
] as const)(
  'keeps the forwarded message folded in a forward reopened by Undo when %s',
  async (_how, durable) => {
    vi.useFakeTimers();
    const context = undoAfterSend(durable);
    const request = forwardRequest();
    const sender = mountReplyComposer(
      context,
      () => parent,
      { draft: message('draft', { is_draft: true, replying_to_id: 'parent' }) },
      { replyRequest: request }
    );
    sender.edit('FYI, see below');
    await request.click('forward');
    sender.form.setRecipients('to', [teammate]);
    expect(sender.quoteCollapsed()).toBe(true);
    await sender.sendEmail();
    sender.dispose();
    pressUndo(context);
    await vi.advanceTimersByTimeAsync(0);

    // The reopened box reads the restored draft, forwarded message included.
    const restoredHtml = decodeBase64Utf8(
      vi.mocked(context.delivery.sendMessage).mock.calls[0][0].message
        .body_html ?? ''
    );
    expect(restoredHtml).toContain('Forwarded message');
    const reopened = mountReplyComposer(context, () => parent, {
      draft: message('draft', {
        is_draft: true,
        replying_to_id: 'parent',
        body_html_sanitized: restoredHtml,
      }),
      preloadedHtml: restoredHtml,
    });
    const root = document.createElement('div');
    root.contentEditable = 'true';
    document.body.append(root);
    reopened.editor.setRootElement(root);
    const focus = vi.spyOn(reopened.editor, 'focus');
    try {
      await vi.advanceTimersByTimeAsync(500);

      expect(reopened.form.replyAppended()).toBe(true);
      expect(reopened.quoteCollapsed()).toBe(true);
      // The recipients are already there: the caret goes back to the note.
      expect(focus).toHaveBeenCalled();
      expect(caretAtEndOf(reopened.editor, 'FYI, see below')).toBe(true);
      expect(browserCaretIn(root)).toBe(true);
    } finally {
      reopened.dispose();
    }
  }
);

// When this fails, a new message reopened by Undo puts the keyboard in To,
// or nowhere, instead of back at the end of the message.
it.each([
  // The view reads the draft the send queue put back and passes it in.
  ['restored by the send queue', true],
  ['restored by Undo', false],
] as const)(
  'puts the cursor at the end of a new message reopened by Undo when %s',
  async (_how, durable) => {
    vi.useFakeTimers();
    const context = undoAfterSend(durable);
    const host = { showThread: vi.fn(), showDraft: vi.fn() };
    const sender = mountEmailComposer(context, host);
    sender.edit('Undone message');
    sender.state.context.onSend();
    await vi.advanceTimersByTimeAsync(1);
    sender.dispose();
    pressUndo(context);
    await vi.advanceTimersByTimeAsync(0);
    expect(host.showDraft).toHaveBeenCalledWith('draft');

    const reopened = mountEmailComposer(context, host, {
      draftId: 'draft',
      ...(durable && { draft: message('draft', { is_draft: true }) }),
    });
    // The body editor mounts on the restored message, then says it is ready.
    setEmailEditorText(reopened.editor, 'Undone message');
    const root = document.createElement('div');
    root.contentEditable = 'true';
    document.body.append(root);
    reopened.editor.setRootElement(root);
    const focus = vi.spyOn(reopened.editor, 'focus');
    reopened.state.context.onEditorInitialized?.(reopened.editor);
    try {
      await vi.advanceTimersByTimeAsync(500);

      expect(reopened.state.context.focusRecipientsOnMount).toBe(false);
      expect(focus).toHaveBeenCalled();
      expect(caretAtEndOf(reopened.editor, 'Undone message')).toBe(true);
      expect(browserCaretIn(root)).toBe(true);
    } finally {
      reopened.dispose();
    }
  }
);

// When this fails, Undo folds a quote the user had opened before Send.
it('keeps a quote the user showed before Send showing after Undo', async () => {
  vi.useFakeTimers();
  const context = undoAfterSend(false);
  const sender = mountReplyComposer(context, () => parent, {
    draft: message('draft', { is_draft: true, replying_to_id: 'parent' }),
  });
  sender.edit('See the thread below');
  sender.toggleQuotedText();
  await vi.advanceTimersByTimeAsync(0);
  expect(sender.form.replyAppended()).toBe(true);
  expect(sender.quoteCollapsed()).toBe(false);
  await sender.sendEmail();
  sender.dispose();
  pressUndo(context);
  await vi.advanceTimersByTimeAsync(0);

  const reopened = mountReplyComposer(context, () => parent, {
    draft: message('draft', { is_draft: true, replying_to_id: 'parent' }),
  });
  try {
    await vi.advanceTimersByTimeAsync(500);

    expect(reopened.form.replyAppended()).toBe(true);
    expect(reopened.quoteCollapsed()).toBe(false);
  } finally {
    reopened.dispose();
  }
});

// When this fails, a send that fails pulls the keyboard back into the reply
// after the user moved on to something else.
it('leaves the keyboard where the user moved it when a send fails', async () => {
  vi.useFakeTimers();
  const context = createComposeContext();
  context.delivery.sendMessage = vi.fn(async () => {
    throw new Error('provider rejected the send');
  });
  const reply = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  const focus = vi.spyOn(reply.editor, 'focus');
  const search = document.createElement('input');
  document.body.append(search);
  try {
    reply.edit('Will not send');
    await vi.advanceTimersByTimeAsync(600);
    const sending = reply.sendEmail();
    search.focus();
    await sending;
    focus.mockClear();
    await vi.advanceTimersByTimeAsync(500);

    expect(context.notices.feedback.failure).toHaveBeenCalledWith(
      'Failed to send email'
    );
    expect(focus).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(search);
  } finally {
    reply.dispose();
  }
});

// When this fails, a reply Undo put back as a draft takes the keyboard when
// the user later steps to its thread, and the next j is typed into it.
it('leaves a reply undone from elsewhere waiting when its thread opens later', async () => {
  vi.useFakeTimers();
  const context = undoAfterSend(true);
  const sender = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  sender.edit('Undone from the inbox');
  await sender.sendEmail();
  sender.dispose();
  pressUndo(context);
  await vi.advanceTimersByTimeAsync(60_000);

  const later = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  const focus = vi.spyOn(later.editor, 'focus');
  try {
    await vi.advanceTimersByTimeAsync(500);

    expect(focus).not.toHaveBeenCalled();
  } finally {
    later.dispose();
  }
});

// When this fails, the caret after Undo on a forward with nothing typed
// lands inside the folded forwarded message, and typing goes there.
it('gives a forward with nothing above its forwarded message a line to type on', () => {
  const editor = createEmailEditor();
  registerToggleAppendedThread(editor);
  editor.dispatchCommand(TOGGLE_APPEND_EMAIL_THREAD_COMMAND, {
    replyingTo: parent,
    replyType: 'forward',
    visible: true,
  });
  editor.update(
    () => {
      for (const child of $getRoot().getChildren())
        if (child.getTextContent().trim() === '') child.remove();
    },
    { discrete: true }
  );
  expect(
    editor.read(() => $getRoot().getFirstChild()?.getTextContent() ?? '')
  ).toContain('Forwarded message');

  editor.update(() => $selectEndOfNote('parent'), { discrete: true });

  editor.read(() => {
    const first = $getRoot().getFirstChildOrThrow();
    expect(first.getTextContent()).toBe('');
    const selection = $getSelection();
    expect($isRangeSelection(selection)).toBe(true);
    expect(
      $isRangeSelection(selection) &&
        selection.anchor.getNode().getTopLevelElement()?.is(first)
    ).toBe(true);
  });
});

// When this fails, the caret after Undo on a reply that ends in an image or a
// rule lands at the start of the folded quote, and typing goes there.
it('gives a note that ends in a block such as a rule a line to type on', () => {
  const editor = createEmailEditor();
  registerToggleAppendedThread(editor);
  editor.update(
    () => {
      $getRoot()
        .clear()
        .append(
          $createParagraphNode().append($createTextNode('See the chart')),
          $createHorizontalRuleNode()
        );
    },
    { discrete: true }
  );
  editor.dispatchCommand(TOGGLE_APPEND_EMAIL_THREAD_COMMAND, {
    replyingTo: parent,
    replyType: 'reply',
    visible: true,
  });

  editor.update(() => $selectEndOfNote('parent'), { discrete: true });

  editor.read(() => {
    const selection = $getSelection();
    expect($isRangeSelection(selection)).toBe(true);
    if (!$isRangeSelection(selection)) return;
    const line = selection.anchor.getNode().getTopLevelElementOrThrow();
    expect(line.getTextContent()).toBe('');
    expect(line.getPreviousSibling()?.getType()).toBe('horizontalrule');
  });
});

// When this fails, a reply box that stayed open loses its fold or its caret
// when the draft Undo restored reloads into it, before or after Undo lands.
it.each(['before', 'after'] as const)(
  'keeps an open forward folded with the cursor in its note when its draft reloads %s Undo',
  async (when) => {
    vi.useFakeTimers();
    const context = undoAfterSend(true);
    let reloaded: ((event: EmailDraftRestoration) => void) | undefined;
    context.drafts.watchRestorations = (listener) => {
      reloaded = listener;
      return () => {};
    };
    // The draft Undo restored: what was sent, forwarded message included.
    let restoredHtml = '';
    context.drafts.readDraft = vi.fn(async () => ({
      draft: message('draft', {
        is_draft: true,
        replying_to_id: 'parent',
        body_html_sanitized: restoredHtml,
      }),
      persistence: 'queued' as const,
    }));
    const request = forwardRequest();
    const box = mountReplyComposer(
      context,
      () => parent,
      { draft: message('draft', { is_draft: true, replying_to_id: 'parent' }) },
      { replyRequest: request }
    );
    const root = document.createElement('div');
    root.contentEditable = 'true';
    document.body.append(root);
    box.editor.setRootElement(root);
    try {
      box.edit('FYI, see below');
      await request.click('forward');
      box.form.setRecipients('to', [teammate]);
      await box.sendEmail();
      restoredHtml = decodeBase64Utf8(
        vi.mocked(context.delivery.sendMessage).mock.calls[0][0].message
          .body_html ?? ''
      );
      const reload = () =>
        reloaded?.({
          draftId: 'draft',
          originalDraftId: 'draft',
          threadId: 'thread',
          inboxId: 'inbox',
          replyingToId: 'parent',
        });
      const focus = vi.spyOn(box.editor, 'focus');

      if (when === 'before') reload();
      pressUndo(context);
      await vi.advanceTimersByTimeAsync(0);
      if (when === 'after') reload();
      await vi.advanceTimersByTimeAsync(500);

      expect(box.form.replyAppended()).toBe(true);
      expect(box.quoteCollapsed()).toBe(true);
      expect(focus).toHaveBeenCalledOnce();
      expect(caretAtEndOf(box.editor, 'FYI, see below')).toBe(true);
      expect(browserCaretIn(root)).toBe(true);
    } finally {
      box.dispose();
    }
  }
);

// When this fails, Undo's cursor and the restored draft reloading after it
// either pull the keyboard out of a control the user opened right away (the
// send-time picker closes by itself), or leave a user who stayed in the note,
// or clicked back into it, without a cursor once the reload lands.
it.each([
  ['nothing else', 150, 'nothing', 2],
  ['nothing else, the note keeping focus', 150, 'kept', 2],
  ['a click into the note', 150, 'note', 2],
  ["the picker before Undo's cursor lands", 50, 'picker', 0],
  ["the picker after Undo's cursor lands", 150, 'picker', 1],
] as const)(
  'keeps the keyboard where the user put it after Undo: %s',
  async (_case, wait, clicked, focusCalls) => {
    vi.useFakeTimers();
    const context = undoAfterSend(true);
    let reloaded: ((event: EmailDraftRestoration) => void) | undefined;
    context.drafts.watchRestorations = (listener) => {
      reloaded = listener;
      return () => {};
    };
    let restoredHtml = '';
    context.drafts.readDraft = vi.fn(async () => ({
      draft: message('draft', {
        is_draft: true,
        replying_to_id: 'parent',
        body_html_sanitized: restoredHtml,
      }),
      persistence: 'queued' as const,
    }));
    const box = mountReplyComposer(context, () => parent, {
      draft: message('draft', { is_draft: true, replying_to_id: 'parent' }),
    });
    const root = document.createElement('div');
    root.setAttribute('contenteditable', 'true');
    document.body.append(root);
    box.editor.setRootElement(root);
    const picker = document.createElement('input');
    document.body.append(picker);
    // A focused note makes Lexical measure the caret, which jsdom can't.
    Object.defineProperty(Range.prototype, 'getBoundingClientRect', {
      configurable: true,
      value: () => new DOMRect(),
    });
    try {
      box.edit('Works for me.');
      await box.sendEmail();
      restoredHtml = decodeBase64Utf8(
        vi.mocked(context.delivery.sendMessage).mock.calls[0][0].message
          .body_html ?? ''
      );
      const focus = vi.spyOn(box.editor, 'focus');
      pressUndo(context);
      await vi.advanceTimersByTimeAsync(wait);

      if (clicked === 'note' || clicked === 'picker') {
        const target = clicked === 'note' ? root : picker;
        target.dispatchEvent(new Event('pointerdown', { bubbles: true }));
        target.focus();
        target.dispatchEvent(new Event('pointerup', { bubbles: true }));
      }
      // The reload disables the note while it lands, which blurs it.
      if (clicked === 'nothing' || clicked === 'note') root.blur();
      reloaded?.({
        draftId: 'draft',
        originalDraftId: 'draft',
        threadId: 'thread',
        inboxId: 'inbox',
        replyingToId: 'parent',
      });
      await vi.waitFor(() =>
        expect(context.drafts.readDraft).toHaveBeenCalled()
      );
      await vi.advanceTimersByTimeAsync(500);

      expect(focus).toHaveBeenCalledTimes(focusCalls);
      if (clicked === 'picker') {
        expect(document.activeElement).toBe(picker);
      } else {
        // Writing the caret is what moves a browser's focus into the note.
        expect(caretAtEndOf(box.editor, 'Works for me.')).toBe(true);
        expect(browserCaretIn(root)).toBe(true);
      }
    } finally {
      box.dispose();
      delete (Range.prototype as Partial<Range>).getBoundingClientRect;
    }
  }
);

/** A reply sent or scheduled with "Works for me.", whose Undo the server
 * answers `answerMs` later. */
async function replyUndoneSlowly(sent: 'send' | 'schedule', answerMs: number) {
  const context = createComposeContext();
  const answer = () => new Promise((resolve) => setTimeout(resolve, answerMs));
  context.delivery.sendMessage = vi.fn(async () => ({
    draftId: 'draft',
    threadId: 'thread',
    inboxId: 'inbox',
  }));
  context.delivery.undoSend = vi.fn(async (input) => {
    await answer();
    await input.onUndone({ draftRestored: true });
  });
  context.drafts.restoreDraft = vi.fn(async () => {
    await answer();
  });
  let reloaded: ((event: EmailDraftRestoration) => void) | undefined;
  context.drafts.watchRestorations = (listener) => {
    reloaded = listener;
    return () => {};
  };
  context.drafts.readDraft = vi.fn(async () => ({
    draft: message('draft', {
      is_draft: true,
      replying_to_id: 'parent',
      body_html_sanitized: '<p>Works for me.</p>',
    }),
    persistence: 'queued' as const,
  }));
  const box = mountReplyComposer(context, () => parent, {
    draft: message('draft', { is_draft: true, replying_to_id: 'parent' }),
  });
  const root = document.createElement('div');
  root.setAttribute('contenteditable', 'true');
  document.body.append(root);
  box.editor.setRootElement(root);
  // A focused note makes Lexical measure the caret, which jsdom can't.
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', {
    configurable: true,
    value: () => new DOMRect(),
  });
  box.edit('Works for me.');
  // Typing leaves the browser's caret after the text, where Lexical finds it
  // again once the restored body is written.
  box.editor.update(() => $selectEndOfNote('parent'), { discrete: true });
  root.blur();
  if (sent === 'schedule')
    box.handleSendTimeChange(new Date(Date.now() + 86_400_000));
  await box.sendEmail();
  return {
    context,
    box,
    root,
    undo() {
      if (sent === 'send') pressUndo(context);
      else
        vi.mocked(context.notices.feedback.success)
          .mock.calls.find(([text]) => text === 'Email scheduled')?.[1]
          ?.actions?.find(({ kind }) => kind === 'undo')
          ?.onClick();
    },
    reload() {
      reloaded?.({
        draftId: 'draft',
        originalDraftId: 'draft',
        threadId: 'thread',
        inboxId: 'inbox',
        replyingToId: 'parent',
      });
    },
    dispose() {
      box.dispose();
      delete (Range.prototype as Partial<Range>).getBoundingClientRect;
    },
  };
}

// When this fails, a control the user opens while Undo goes through, such as
// the send-time picker, closes by itself once the server answers: the cursor
// Undo hands back, or the restored body being written, takes the keyboard.
// Pressing Undo twice must still hand the keyboard back.
it.each([
  ['a sent reply', 'nothing', 'send', 1],
  ['a sent reply', 'the picker', 'send', 0],
  ['a sent reply', 'a second press on Undo', 'send', 1],
  ['a scheduled reply', 'nothing', 'schedule', 1],
  ['a scheduled reply', 'the picker', 'schedule', 0],
  ['a scheduled reply', 'a second press on Undo', 'schedule', 1],
] as const)(
  'Undo on %s, then %s before the server answers',
  async (_reply, clicked, sent, focusCalls) => {
    vi.useFakeTimers();
    const undone = await replyUndoneSlowly(sent, 300);
    const picker = document.createElement('button');
    // The closing notice lets presses through to the text behind it.
    const behindNotice = document.createElement('p');
    document.body.append(picker, behindNotice);
    try {
      const focus = vi.spyOn(undone.box.editor, 'focus');
      undone.undo();
      await vi.advanceTimersByTimeAsync(100);

      if (clicked === 'the picker') {
        const selection = document.getSelection();
        const caret = selection?.anchorNode;
        const offset = selection?.anchorOffset ?? 0;
        picker.dispatchEvent(new Event('pointerdown', { bubbles: true }));
        picker.focus();
        // A browser leaves the caret in the note when a button takes focus;
        // jsdom moves it to the button.
        if (caret) selection?.collapse(caret, offset);
        picker.dispatchEvent(new Event('pointerup', { bubbles: true }));
      } else if (clicked === 'a second press on Undo') {
        behindNotice.dispatchEvent(new Event('pointerdown', { bubbles: true }));
        behindNotice.dispatchEvent(new Event('pointerup', { bubbles: true }));
      }
      await vi.advanceTimersByTimeAsync(1_000);

      expect(focus).toHaveBeenCalledTimes(focusCalls);
      if (clicked === 'the picker') {
        expect(document.activeElement).toBe(picker);
      } else {
        expect(caretAtEnd(undone.box.editor)).toBe(true);
        expect(browserCaretIn(undone.root)).toBe(true);
      }
    } finally {
      undone.dispose();
    }
  }
);

// When this fails, a draft that reloads after a slow Undo opens folded
// differently from how it was sent, without the cursor at its end.
it('puts the cursor back when the draft reloads after a slow Undo', async () => {
  vi.useFakeTimers();
  const undone = await replyUndoneSlowly('schedule', 3_000);
  try {
    const focus = vi.spyOn(undone.box.editor, 'focus');
    undone.undo();
    await vi.advanceTimersByTimeAsync(6_500);
    expect(focus).toHaveBeenCalledOnce();

    undone.reload();
    await vi.waitFor(() =>
      expect(undone.context.drafts.readDraft).toHaveBeenCalled()
    );
    await vi.advanceTimersByTimeAsync(500);

    expect(focus).toHaveBeenCalledTimes(2);
    expect(caretAtEnd(undone.box.editor)).toBe(true);
    expect(browserCaretIn(undone.root)).toBe(true);
  } finally {
    undone.dispose();
  }
});

// When this fails, a saved reply scheduled without an edit reloads when the
// thread reads the schedule back: the notice's Undo then unlocks a box that
// is no longer on screen, and the thread's next read reloads the box under the
// user, closing what they opened in it.
it('keeps a saved reply scheduled without an edit as the box on screen', async () => {
  const context = createComposeContext();
  const onEngaged = vi.fn();
  const box = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
    onEngaged,
  });
  try {
    box.handleSendTimeChange(new Date(Date.now() + 86_400_000));
    expect(onEngaged).not.toHaveBeenCalled();
    await box.sendEmail();
    expect(context.delivery.schedule).toHaveBeenCalledOnce();
    expect(onEngaged).toHaveBeenCalledOnce();
    // Scheduling has the thread read the draft again before it returns.
    expect(onEngaged.mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(context.delivery.schedule).mock.invocationCallOrder[0]!
    );
  } finally {
    box.dispose();
  }
});

// When this fails, a saved reply sent without an edit remounts on the copy
// its send saves first: the box leaves and comes back with the reply's text
// until the send is accepted and closes it.
it('keeps a saved reply sent without an edit as the box on screen', async () => {
  const context = createComposeContext();
  const onEngaged = vi.fn();
  const box = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
    onEngaged,
  });
  try {
    await box.sendEmail();
    expect(context.delivery.sendMessage).toHaveBeenCalledOnce();
    expect(onEngaged).toHaveBeenCalledOnce();
    expect(onEngaged.mock.invocationCallOrder[0]).toBeLessThan(
      vi.mocked(context.drafts.saveDraft).mock.invocationCallOrder[0]!
    );
  } finally {
    box.dispose();
  }
});

// When this fails, a reply box Undo opens before the restored draft reaches it
// claims the older, empty copy, never remounts on the restored one, and the
// user's text is gone.
it('leaves a reply reopened by Undo free to load the restored draft', async () => {
  vi.useFakeTimers();
  const context = undoAfterSend(true);
  const sender = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  sender.edit('Undone reply');
  await sender.sendEmail();
  sender.dispose();
  pressUndo(context);
  await vi.advanceTimersByTimeAsync(0);

  const onEngaged = vi.fn();
  const reopened = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
    onEngaged,
  });
  try {
    await vi.advanceTimersByTimeAsync(500);

    expect(onEngaged).not.toHaveBeenCalled();
  } finally {
    reopened.dispose();
  }
});

// When this fails, the box that remounts on the restored draft right after
// Undo loses the cursor (and a forward its fold) the first box had.
it('puts the cursor back in a reply that remounts on its restored draft', async () => {
  vi.useFakeTimers();
  const context = undoAfterSend(true);
  const sender = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  sender.edit('Undone reply');
  await sender.sendEmail();
  sender.dispose();
  pressUndo(context);
  await vi.advanceTimersByTimeAsync(0);
  const first = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  await vi.advanceTimersByTimeAsync(300);
  first.dispose();

  const remounted = mountReplyComposer(context, undefined, {
    draft: message('draft', { is_draft: true }),
  });
  const root = document.createElement('div');
  root.contentEditable = 'true';
  document.body.append(root);
  remounted.editor.setRootElement(root);
  const focus = vi.spyOn(remounted.editor, 'focus');
  try {
    await vi.advanceTimersByTimeAsync(500);

    expect(focus).toHaveBeenCalled();
    expect(caretAtEnd(remounted.editor)).toBe(true);
    expect(browserCaretIn(root)).toBe(true);
  } finally {
    remounted.dispose();
  }
});

/** A reply as the composer builds it to send, saved as the thread's draft. */
function draftBuiltToSend(note: string) {
  const editor = createEmailEditor(note);
  return message('draft', {
    is_draft: true,
    replying_to_id: 'parent',
    from: { email: 'me@example.com' },
    body_html_sanitized: prepareEmailBody(editor, {
      replyType: 'reply',
      replyingTo: parent,
    })!.bodyHtml,
  });
}

function quoteCopies(html: string) {
  return html.split('Original message text').length - 1;
}

// When this fails, a reply opened while its schedule or send is held, or
// while Undo takes it back, repeats the message it answers: it reads the
// quote the send appended as the note's own text, saves it so, and every
// later send appends the thread again.
it('sends one quote from a reply reopened on the body built to send it', async () => {
  vi.useFakeTimers();
  const context = createComposeContext();
  const draft = draftBuiltToSend('Works for me.');
  const reopened = mountReplyComposer(context, () => parent, {
    draft,
    preloadedHtml: draftEditorHtml(draft),
  });
  let saved: ReturnType<typeof message>;
  try {
    expect(reopened.quoteCollapsed()).toBe(true);
    // Any edit saves the box as it shows the reply.
    reopened.onContentChange('Works for me.');
    await vi.advanceTimersByTimeAsync(1_000);
    expect(context.drafts.saveDraft).toHaveBeenCalled();
    const { draft: save } = vi
      .mocked(context.drafts.saveDraft)
      .mock.calls.at(-1)![0];
    saved = message('draft', {
      is_draft: true,
      replying_to_id: 'parent',
      from: { email: 'me@example.com' },
      body_html_sanitized: decodeBase64Utf8(save.body_html ?? ''),
    });
    expect(quoteCopies(saved.body_html_sanitized ?? '')).toBe(1);
    const { body } = new DOMParser().parseFromString(
      saved.body_html_sanitized ?? '',
      'text/html'
    );
    expect(body.querySelector('div.macro_quote[data-classed-block]')).not.toBe(
      null
    );
  } finally {
    reopened.dispose();
  }

  const next = mountReplyComposer(context, () => parent, {
    draft: saved,
    preloadedHtml: draftEditorHtml(saved),
  });
  try {
    await next.sendEmail();
    expect(context.delivery.sendMessage).toHaveBeenCalledOnce();
    const sent = vi.mocked(context.delivery.sendMessage).mock.calls[0][0];
    expect(quoteCopies(decodeBase64Utf8(sent.message.body_html ?? ''))).toBe(1);
  } finally {
    next.dispose();
  }
});

// When this fails, a saved reply whose quoted message was itself sent from
// Macro reopens with the quote the user had shown folded away.
it('reopens a saved reply quoting a message sent from Macro as it was left', () => {
  const quoted = message('quoted', {
    from: { name: 'Ada Lovelace', email: 'ada@example.com' },
    to: [{ email: 'me@example.com' }],
    subject: 'Numbers',
  });
  const draft = message('draft', {
    is_draft: true,
    replying_to_id: 'quoted',
    from: { email: 'me@example.com' },
    body_html_sanitized:
      '<p>Works for me.</p><div class="macro_quote gmail_quote" data-classed-block="true"><p>On Monday, Ada wrote:</p><blockquote><div>Original message text</div><div class="macro_quote"><blockquote>Earlier</blockquote></div></blockquote></div>',
  });
  const reopened = mountReplyComposer(createComposeContext(), () => quoted, {
    draft,
    preloadedHtml: draftEditorHtml(draft),
  });
  try {
    expect(reopened.form.replyAppended()).toBe(true);
    expect(reopened.quoteCollapsed()).toBe(false);
  } finally {
    reopened.dispose();
  }
});
