import { draftEditorHtml } from '@app/features/email-compose/core/draft-editor-html';
import { plainTextToHtml } from '@app/features/email-compose/core/plain-text-to-html';
import type { ReplyType } from '@app/features/email-compose/core/reply-type';
import {
  type ReplyEditor,
  ReplyInputView,
} from '@app/features/email-compose/views/reply-input';
import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { fireAndForget } from '@core/util/fireAndForget';
import { isEditableInput } from '@core/util/isEditableInput';
import { Layer } from '@ui';
import {
  type Accessor,
  createMemo,
  createSignal,
  onCleanup,
  type Setter,
  Show,
  untrack,
} from 'solid-js';
import { match } from 'ts-pattern';
import { isPersonalMessage } from '../../email-message/core/is-personal-message';
import { DraftReplyInput } from '../components/draft-reply-input';
import { useEmailThreadState } from '../context/email-thread-state-context';
import { useEmailThreadViewContext } from '../context/email-thread-view-context';
import { createDraftRefresh } from '../primitives/draft-refresh';
import { openEmailReplyComposerForMessage } from '../primitives/reply-actions';
import { revealMessageAfterLayout } from '../primitives/scroll-to-message';

interface ThreadReplyInputProps {
  replyingTo: Accessor<EmailMessage | undefined>;
  draft?: EmailMessage;
  setShowReply?: Setter<boolean>;
  markdownDomRef?: (ref: HTMLDivElement) => void | HTMLDivElement;
  unframed?: boolean;
  rewriteInitially?: boolean;
  mobileCompose?: {
    onClose: () => void;
    registerClose: (handler: () => void) => void;
  };
}

/** A reply target owns one editor/form lifetime; changing targets must reset the draft latch. */
export function ThreadReplyInput(props: ThreadReplyInputProps) {
  const ctx = useEmailThreadState();
  // The server's copy of a sent reply is the same target under a new id.
  const target = () => {
    const replyingTo = props.replyingTo();
    return replyingTo ? ctx.messages.cardKey(replyingTo) : undefined;
  };
  return (
    <Show when={target() ?? props.draft?.db_id ?? 'new'} keyed>
      {(_identity) => <ThreadReplyInputSession {...props} />}
    </Show>
  );
}

function ThreadReplyInputSession(props: ThreadReplyInputProps) {
  const ctx = useEmailThreadState();
  const viewContext = useEmailThreadViewContext();
  // Saves and the send go to the message this card shows now, until the
  // card shows another message.
  const ownCard = untrack(() => {
    const replyingTo = props.replyingTo();
    return replyingTo ? ctx.messages.cardKey(replyingTo) : undefined;
  });
  const replyTargetId = () => {
    const replyingTo = props.replyingTo();
    return replyingTo && ctx.messages.cardKey(replyingTo) === ownCard
      ? (replyingTo.db_id ?? undefined)
      : undefined;
  };

  // The seed identity of this composer: which version of which draft it
  // mounts from. When the server sends a newer save of that draft (a thread
  // opened from a cached snapshot revalidates, or the draft was edited on
  // another device), the key changes and the input remounts, seeding from
  // the newer draft through the ordinary mount path — but only until the
  // user engages with the composer. From then on the mounted instance is
  // authoritative (later fetches are typically echoes of its own saves), so
  // the key latches and the input never remounts underneath the user. The
  // latch lifts when another tab saves a newer copy while this box holds
  // nothing that copy lacks, so it shows that copy as it did before.
  const [engaged, setEngaged] = createSignal(!!props.rewriteInitially);
  // When the newer copy was saved. The form seeds recipients and subject from
  // the thread's draft, so the latch lifts once the thread shows that copy,
  // until the box is used again.
  const [newerCopySavedAt, setNewerCopySavedAt] = createSignal<number>();
  const engage = () => {
    setNewerCopySavedAt(undefined);
    setEngaged(true);
  };
  const newerCopyShown = () => {
    const savedAt = newerCopySavedAt();
    const shown = props.draft?.updated_at;
    return savedAt !== undefined && !!shown && Date.parse(shown) >= savedAt;
  };
  const latched = () => engaged() && !newerCopyShown();
  const seedKey = createMemo<string>((prev) =>
    latched() && prev !== undefined
      ? prev
      : props.draft
        ? `${props.draft.db_id}:${props.draft.updated_at}`
        : 'no-draft'
  );

  const [replyEditor, setReplyEditor] = createSignal<ReplyEditor>();
  const [rewrite, setRewrite] = createSignal<
    | { phase: 'closed' }
    | { phase: 'editing' | 'writing' | 'error'; instruction: string }
  >(
    props.rewriteInitially
      ? { phase: 'editing', instruction: '' }
      : { phase: 'closed' }
  );
  createDraftRefresh({
    unedited: () => !latched(),
    present: viewContext.thread.present ?? (() => true),
    refresh: ctx.query.refetch,
  });
  const rewriteInstruction = () => {
    const current = rewrite();
    return current.phase === 'closed' ? '' : current.instruction;
  };
  const rewriting = () => rewrite().phase === 'writing';
  let rewriteAttempt = 0;
  const cancelRewrite = () => {
    setRewrite({ phase: 'closed' });
    replyEditor()?.focus();
  };
  const submitRewrite = async (instruction: string) => {
    const capability = viewContext.draftReply;
    const editor = replyEditor();
    if (
      !capability ||
      !editor ||
      editor.disabled() ||
      capability.offline() ||
      capability.writing() ||
      rewriting()
    )
      return;
    const attempt = ++rewriteAttempt;
    const id = draftId();
    const text = editor.text();
    engage();
    setRewrite({ phase: 'writing', instruction });
    const written = await capability.rewrite(instruction, text);
    if (!mounted || attempt !== rewriteAttempt) return;
    if (id !== draftId() || replyEditor() !== editor) {
      setRewrite({ phase: 'error', instruction });
      return;
    }
    setRewrite(
      written === undefined
        ? { phase: 'error', instruction }
        : { phase: 'closed' }
    );
    if (written === undefined) return;
    if (editor.disabled() || editor.text() !== text) {
      setRewrite({ phase: 'error', instruction });
      return;
    }
    editor.replace(written);
    editor.focus();
  };

  const draftHTML = createMemo(() => {
    const draft = props.draft;
    if (!draft) return '';
    const html = draftEditorHtml(draft);
    if (html) return html;
    return draft.body_text ? plainTextToHtml(draft.body_text) : '';
  });

  // Read by id: the draft is a new object on every thread read, and the
  // host's footer must not be rebuilt under the composer each time.
  const draftId = createMemo(() => props.draft?.db_id);
  const draftOrigin = createMemo(() => {
    const id = draftId();
    return id
      ? viewContext.rendering.renderDraftOrigin?.(id, {
          onRewrite: () => {
            if (replyEditor()?.disabled()) return;
            engage();
            setRewrite({ phase: 'editing', instruction: '' });
          },
        })
      : undefined;
  });

  function focusMessage(id: string) {
    ctx.messages.setFocused(id);
    const message = ctx
      .messagesContainerRef()
      ?.querySelector<HTMLElement>(
        `[data-message-body-id="${CSS.escape(id)}"]`
      );
    const card = message?.closest<HTMLElement>('[tabindex="0"]');
    card?.focus({ preventScroll: true });
    return !!card;
  }

  // The card above a sent reply folds, closing its composer before the send
  // is accepted. By then the reader may be typing in a reply opened since.
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });
  const typingElsewhere = () =>
    !mounted && isEditableInput(document.activeElement);

  // R or Reply pressed while the reply was sending answers the reply sent.
  function replyToSent(newMessageId: string, replyType: ReplyType) {
    const messages = ctx.messages.list();
    const message = messages.find((shown) =>
      ctx.messages.sameMessage(newMessageId, shown.db_id)
    );
    if (!message) return false;
    return openEmailReplyComposerForMessage({
      ctx,
      isTouch: viewContext.thread.isTouch(),
      message,
      replyType,
      isLastMessage: messages.at(-1)?.db_id === message.db_id,
    });
  }

  async function afterSend(
    newMessageId: string | null,
    sent?: { queuedOffline: boolean; replyNext?: ReplyType }
  ) {
    // Collapse the input after sending (Gmail-style).
    props.setShowReply?.(false);

    if (sent?.queuedOffline) {
      (ctx.returnToList ?? viewContext.composeHost?.goBack)?.();
      return;
    }
    if (!newMessageId) return;

    const typing = typingElsewhere();
    if (!typing) focusMessage(newMessageId);
    const replying =
      !typing && !!sent?.replyNext && replyToSent(newMessageId, sent.replyNext);
    await ctx.query.refetch();
    if (replying || typingElsewhere()) return;
    revealMessageAfterLayout(
      newMessageId,
      ctx.messages.list(),
      ctx.messagesListRef()
    );
  }

  return (
    <Show when={ctx.drafts.initialDraftsSettled()}>
      <Show when={seedKey()} keyed>
        {(seed) => (
          <Layer depth={props.mobileCompose ? 0 : 2}>
            <ReplyInputView
              context={viewContext.compose}
              generating={rewriting}
              suppressAutofocus={() => rewrite().phase !== 'closed'}
              onEditorReady={(editor) => {
                setReplyEditor(editor);
              }}
              onReloadDraft={() => {
                setEngaged(false);
                fireAndForget(ctx.query.refetch(), 'thread-reply-input');
              }}
              host={viewContext.composeHost}
              session={{
                thread: ctx.thread,
                recipientOptions: ctx.recipientOptions,
                ownsThreadInbox: () => ctx.permissions().isOwner,
                replyTargetId,
                isPersonalReply: () => {
                  const message = props.replyingTo();
                  return (
                    !!message &&
                    isPersonalMessage(
                      message,
                      viewContext.thread.viewerEmail(),
                      ctx.messages.personalSenders()
                    )
                  );
                },
                onDraftRemoved: () => {
                  const id = props.replyingTo()?.db_id;
                  if (id) ctx.drafts.deleteDraftForMessage(id);
                },
                replyRequest: {
                  replyType: () =>
                    ctx.messages.sameMessage(
                      ctx.replyRequest.messageId(),
                      props.replyingTo()?.db_id
                    )
                      ? ctx.replyRequest.replyType()
                      : undefined,
                  clear: ctx.replyRequest.clear,
                },
                exitToThread: (target) => {
                  const id = match(target)
                    .with('last', () => ctx.messages.list().at(-1)?.db_id)
                    // With no message selected, the one it answers.
                    .with(
                      'selected',
                      () =>
                        ctx.messages.focusedId() ?? props.replyingTo()?.db_id
                    )
                    .with('replied', () => replyTargetId())
                    .exhaustive();
                  if (!id) return false;
                  return focusMessage(id);
                },
              }}
              sourceEntityId={
                ctx.thread()?.db_id ??
                props.replyingTo()?.thread_db_id ??
                props.draft?.thread_db_id ??
                ''
              }
              replyingTo={props.replyingTo}
              draft={props.draft}
              preloadedHtml={draftHTML()}
              formSeed={seed}
              onEngaged={engage}
              onNewerCopy={(copy) => setNewerCopySavedAt(copy.updatedAt)}
              sideEffectOnSend={afterSend}
              onMarkDone={(options) =>
                options?.navigate
                  ? ctx.archiveThreadAndAdvance(options)
                  : ctx.archiveThread(options)
              }
              setShowReply={props.setShowReply}
              markdownDomRef={props.markdownDomRef}
              unframed={props.unframed}
              mobileCompose={props.mobileCompose}
              isEditingExisting={
                props.replyingTo() == null && props.draft != null
              }
              footer={
                <Show
                  when={rewrite().phase !== 'closed'}
                  fallback={draftOrigin()}
                >
                  <div class="px-3 py-1.5">
                    <DraftReplyInput
                      rewrite
                      instruction={rewriteInstruction()}
                      writing={rewriting()}
                      error={rewrite().phase === 'error'}
                      disabled={
                        viewContext.draftReply?.offline() ||
                        viewContext.draftReply?.writing() ||
                        replyEditor()?.disabled()
                      }
                      onCancel={cancelRewrite}
                      onSubmit={(instruction) =>
                        fireAndForget(
                          submitRewrite(instruction),
                          'email-rewrite'
                        )
                      }
                    />
                  </div>
                </Show>
              }
            />
          </Layer>
        )}
      </Show>
    </Show>
  );
}
