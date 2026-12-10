import { createMemo, createRoot } from 'solid-js';
import { message } from '../../email-message/tests/messages';
import type { EmailComposeContext } from '../context/compose-capabilities';
import type { EmailReplySession } from '../context/email-form-inputs';
import { createEmailFormState } from '../primitives/email-form-state';
import { registerToggleAppendedThread } from '../primitives/prepare-email-body';
import {
  createReplyComposer,
  type ReplyComposerOptions,
} from '../primitives/reply-composer';
import { createEmailEditor, setEmailEditorText } from './editor';

/** A reply composer on a real, connected editor, addressed to a thread of one message. */
export function mountReplyComposer(
  composeContext: EmailComposeContext,
  replyingTo = () => message('parent'),
  callbacks: Pick<
    ReplyComposerOptions,
    | 'draft'
    | 'initialSavedDraftId'
    | 'retriedLoad'
    | 'localDraft'
    | 'preloadedHtml'
    | 'sideEffectOnSend'
    | 'onMarkDone'
    | 'setShowReply'
    | 'onEngaged'
    | 'onNewerCopy'
    | 'suppressAutofocus'
  > &
    Partial<Pick<ReplyComposerOptions, 'focusAfterReplyRequest'>> = {},
  thread: {
    inboxVisible?: boolean;
    replyRequest?: EmailReplySession['replyRequest'];
    replyTargetId?: EmailReplySession['replyTargetId'];
    exitToThread?: EmailReplySession['exitToThread'];
    container?: () => HTMLDivElement | undefined;
  } = {}
) {
  return createRoot((dispose) => {
    const editor = createEmailEditor('Ready to send');
    registerToggleAppendedThread(editor);
    const parent = replyingTo();
    const form = createEmailFormState(
      {
        viewerEmail: composeContext.viewerEmail,
        inboxes: composeContext.accounts.inboxes,
      },
      { type: 'replying_to', messageId: parent.db_id },
      {
        getMessageById: () => parent,
        getDraftForMessageReply: () => callbacks.draft,
      }
    );
    const state = createReplyComposer(
      {
        ...callbacks,
        ...composeContext,
        focusAfterReplyRequest:
          callbacks.focusAfterReplyRequest ?? (() => true),
        sourceEntityId: 'thread',
        replyingTo,
        session: {
          thread: () => ({
            db_id: 'thread',
            link_id: 'inbox',
            inbox_visible: thread.inboxVisible ?? false,
          }),
          recipientOptions: () => [],
          replyTargetId: thread.replyTargetId,
          ownsThreadInbox: () => true,
          isPersonalReply: () => false,
          onDraftRemoved() {},
          exitToThread: thread.exitToThread ?? (() => false),
          replyRequest: thread.replyRequest ?? {
            replyType: () => undefined,
            clear() {},
          },
        },
      },
      () => editor,
      {
        container: thread.container ?? (() => undefined),
        footer: () => undefined,
      },
      () => form
    );
    state.handleEditorConnect();
    state.onContentChange('Ready to send');
    return {
      ...state,
      editor,
      sendActionDisabled: createMemo(state.sendActionDisabled),
      dispose,
      edit(text: string) {
        setEmailEditorText(editor, text);
        state.onContentChange(text);
      },
    };
  });
}
