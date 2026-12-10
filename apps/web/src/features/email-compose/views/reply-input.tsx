import { EmailAttachmentPill } from '@app/features/email-message/components/attachment-pill';
import { reloadApp } from '@app/observability/reload';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { FileDropOverlay } from '@core/component/FileDropOverlay';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import { iosCursorScrollPlugin } from '@core/component/LexicalMarkdown/plugins/ios-cursor-scroll';
import { keyboardShortcutsPlugin } from '@core/component/LexicalMarkdown/plugins/keyboard-shortcuts';
import { $canOutdentSelection } from '@core/component/LexicalMarkdown/plugins/tab-indentation';
import { fileFolderDrop } from '@core/directive/fileFolderDrop';
import { fileSelector } from '@core/directive/fileSelector';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { useTouchOutsideToDismissKeyboard } from '@core/mobile/useTouchOutsideToDismissKeyboard';
import DotsThree from '@icon/system/regular/dots-three.svg';
import Paperclip from '@icon/system/regular/paperclip.svg';
import Trash from '@icon/system/regular/trash.svg';
import { ToggleButton as KToggleButton } from '@kobalte/core/toggle-button';
import { isIOS } from '@solid-primitives/platform';
import { Button, cn, SendButton, Surface, Tooltip } from '@ui';
import type { LexicalEditor } from 'lexical';
import {
  $getRoot,
  COMMAND_PRIORITY_CRITICAL,
  COMMAND_PRIORITY_LOW,
  KEY_ESCAPE_COMMAND,
  KEY_TAB_COMMAND,
} from 'lexical';
import {
  children,
  createResource,
  createSignal,
  For,
  type JSX,
  onMount,
  Show,
} from 'solid-js';
import { MessageOperationRecovery } from '../../email-message/views/message-operation-recovery';
import { createAttachmentViewer } from '../components/attachment-viewer';
import { CreateEventButton } from '../components/create-event-button';
import {
  DraftLoadError,
  PendingReply,
  ReloadingDraft,
  ReplyDraftSkeleton,
} from '../components/draft-load-states';
import { DraftSyncStatus } from '../components/draft-sync-status';
import { EmailDateSelector } from '../components/email-date-selector';
import {
  EmailScheduleBar,
  EmailScheduleSummary,
} from '../components/email-schedule-summary';
import { MobileReplyToolbar } from '../components/mobile-reply-toolbar';
import { SignaturePreview } from '../components/signature-preview';
import type { EmailComposeContext } from '../context/compose-capabilities';
import { getOrInitEmailFormContext } from '../context/email-form-context';
import { draftEditorHtml } from '../core/draft-editor-html';
import { proposesMeeting } from '../core/meeting-intent';
import { plainTextToHtml } from '../core/plain-text-to-html';
import { registerCcBccHotkeys } from '../primitives/cc-bcc-hotkeys';
import { registerDraftActionHotkeys } from '../primitives/draft-action-hotkeys';
import { createDraftLoadRetry } from '../primitives/draft-load-retry';
import { serverDraftSeedId } from '../primitives/draft-session';
import { createDraftSyncStatus } from '../primitives/draft-sync-status';
import { getScheduleSelection } from '../primitives/email-send-schedule';
import { EMAIL_FORMAT_SHORTCUTS } from '../primitives/format-shortcuts';
import { registerToggleAppendedThread } from '../primitives/prepare-email-body';
import {
  $writtenText,
  createWrittenText,
  replaceWrittenText,
} from '../primitives/written-text';
import { ReplyEnvelope } from './reply-envelope';

false && fileFolderDrop;
false && fileSelector;

import { fireAndForget } from '@core/util/fireAndForget';
import {
  createReplyComposer,
  type ReplyComposerOptions,
} from '../primitives/reply-composer';

export type ReplyEditor = {
  text: () => string;
  replace: (text: string) => void;
  focus: () => void;
  disabled: () => boolean;
};

type ReplyInputViewProps = Omit<
  ReplyComposerOptions,
  | 'drafts'
  | 'attachmentStorage'
  | 'delivery'
  | 'draftLifecycle'
  | 'notices'
  | 'accounts'
  | 'connectivity'
  | 'editorFiles'
  | 'viewerEmail'
  | 'recordMention'
  | 'focusAfterReplyRequest'
  | 'initialSavedDraftId'
  | 'retriedLoad'
> & {
  context: EmailComposeContext;
  onEditorReady?: (editor: ReplyEditor) => void;
  onReloadDraft?: () => void;
  markdownDomRef?: (ref: HTMLDivElement) => void | HTMLDivElement;
  unframed?: boolean;
  /**
   * The host's own footer: on desktop the reply card's, under the composer;
   * on phones under the draft's body.
   */
  footer?: JSX.Element;
  mobileCompose?: {
    onClose: () => void;
    registerClose: (handler: () => void) => void;
  };
};
export function ReplyInputView(props: ReplyInputViewProps) {
  const initialId = props.draft?.db_id;
  const read = props.context.drafts.readDraft;
  const [saved, { refetch }] = createResource(
    () => read && initialId,
    async (id) => await read!(id)
  );
  const retry = createDraftLoadRetry(refetch);
  const initialSavedDraftId = () => serverDraftSeedId(initialId, saved());
  const restoredHtml = () => {
    const draft = saved()?.draft;
    if (!draft) return props.preloadedHtml;
    // Saved HTML is authoritative even when empty: stale plain text must not
    // refill a reply the user cleared.
    if (draft.body_html_sanitized != null) return draftEditorHtml(draft) ?? '';
    return draft.body_text ? plainTextToHtml(draft.body_text) : '';
  };
  return (
    <Show
      when={!saved.loading}
      fallback={
        <PendingReply
          mobileCompose={props.mobileCompose}
          scheduleEnabled={props.context.presentation.scheduleEnabled}
        >
          <ReloadingDraft onMount={retry.holdLoading}>
            <ReplyDraftSkeleton mobile={!!props.mobileCompose} />
          </ReloadingDraft>
        </PendingReply>
      }
    >
      <Show
        when={!saved.error}
        fallback={
          <PendingReply
            mobileCompose={props.mobileCompose}
            scheduleEnabled={props.context.presentation.scheduleEnabled}
          >
            <DraftLoadError
              onRetry={retry.retry}
              onMountRetry={retry.holdRetry}
            />
          </PendingReply>
        }
      >
        <LoadedReplyInputView
          {...props}
          draft={saved()?.draft ?? props.draft}
          initialSavedDraftId={initialSavedDraftId()}
          takeRetriedFocus={retry.takeFocus}
          localDraft={saved()?.local}
          localAttachments={saved()?.attachments}
          preloadedHtml={restoredHtml()}
        />
      </Show>
    </Show>
  );
}

function LoadedReplyInputView(
  props: ReplyInputViewProps &
    Pick<ReplyComposerOptions, 'initialSavedDraftId'> & {
      /** Whether this reply takes the keyboard after a Retry; asked once, as it mounts. */
      takeRetriedFocus: () => boolean;
    }
) {
  const composeContext = props.context;
  const footer = children(() => props.footer);
  const ctx = props.session;
  const [isDragging, setIsDragging] = createSignal<boolean>();
  let composeContainerRef: HTMLDivElement | undefined;
  let bottomBarRef: HTMLDivElement | undefined;
  const [editor, setEditor] = createSignal<LexicalEditor>();
  const state = createReplyComposer(
    {
      generating: props.generating,
      suppressAutofocus: props.suppressAutofocus,
      drafts: composeContext.drafts,
      operations: composeContext.operations,
      attachmentStorage: composeContext.attachmentStorage,
      delivery: composeContext.delivery,
      draftLifecycle: composeContext.draftLifecycle,
      notices: composeContext.notices,
      accounts: composeContext.accounts,
      connectivity: composeContext.connectivity,
      editorFiles: composeContext.editorFiles,
      viewerEmail: composeContext.viewerEmail,
      recordMention: composeContext.recordMention,
      focusAfterReplyRequest: () => !composeContext.presentation.isTouch(),
      session: props.session,
      sourceEntityId: props.sourceEntityId,
      replyingTo: props.replyingTo,
      isEditingExisting: props.isEditingExisting,
      draft: props.draft,
      initialSavedDraftId: props.initialSavedDraftId,
      retriedLoad: props.takeRetriedFocus(),
      localDraft: props.localDraft,
      localAttachments: props.localAttachments,
      preloadedHtml: props.preloadedHtml,
      formSeed: props.formSeed,
      onEngaged: props.onEngaged,
      onNewerCopy: props.onNewerCopy,
      sideEffectOnSend: props.sideEffectOnSend,
      onMarkDone: props.onMarkDone,
      setShowReply: props.setShowReply,
      host: props.host,
    },
    editor,
    { container: () => composeContainerRef, footer: () => bottomBarRef },
    getOrInitEmailFormContext
  );
  props.onEditorReady?.({
    text: () => editor()?.getEditorState().read($writtenText) ?? '',
    replace: (text) => {
      const current = editor();
      if (!current) return;
      replaceWrittenText(current, text);
      state.scheduleDraftSave();
    },
    focus: () => editor()?.focus(),
    disabled: state.rewriteDisabled,
  });
  const sync = createDraftSyncStatus({
    drafts: composeContext.drafts,
    connectivity: composeContext.connectivity,
    draftId: state.savedDraftId,
    localSaveState: state.localSaveState,
    retry: state.retryDraft,
    discard: state.deleteDraftAndReset,
  });
  const {
    form,
    activeInboxId,
    activeInboxEmail,
    setIncludeSignature,
    setScrollContainer,
    composerExpanded,
    setComposerExpanded,
    quoteCollapsed,
    setQuoteCollapsed,
    savedDraftId,
    handleEditorConnect,
    isSending,
    collectDraft,
    scheduleDraftSave,
    persistDraftOnSenderSwitch,
    sendEmail,
    deleteDraftAndReset,
    handleAddAttachments,
    handleRemoveAttachment,
    handleSendTimeChange,
    scheduleState,
    selectedSendTime,
    scheduleActionLabel,
    scheduleOperation,
    cancelSchedule,
    checkScheduleStatus,
    schedulePickerDisabled,
    editingDisabled,
    sendUnavailableReason,
    sendActionDisabled,
    toggleQuotedText,
  } = state;
  const sendActionHidden = () =>
    composeContext.presentation.isTouch() &&
    !state.hasBodyText() &&
    state.replyType() !== 'forward';
  const quotedContent = () =>
    state.replyType() === 'forward' ? 'forwarded message' : 'quoted text';
  const quoteToggleLabel = () =>
    `${form.replyAppended() ? 'Hide' : 'Show'} ${quotedContent()}`;
  const signatureHtml = () => state.signatureHtml();
  const writtenText = createWrittenText(editor);
  const createEvent = () => {
    const recipients = form.recipients();
    composeContext.calendarEvents?.open({
      subject: form.subject() || (props.replyingTo()?.subject ?? ''),
      guests: [...recipients.to, ...recipients.cc].map(
        (recipient) => recipient.data.email
      ),
      text: [writtenText(), props.replyingTo()?.body_text ?? '']
        .filter(Boolean)
        .join('\n\n'),
    });
  };
  // Opening the send-time menu is a composer action before the user types,
  // like Back: a newer copy of the draft must not remount the box under it.
  const engageFromTimeMenu = () => {
    props.onEngaged?.();
    state.setTimeMenuOpen(true);
  };
  const closeTimeMenu = () => state.setTimeMenuOpen(false);
  // Leaving the full-screen reply (Back, Escape, a swipe, navigating away)
  // keeps what was written as its draft; deleting is the composer's trash or
  // the draft's card in the thread. A reply with nothing written has nothing
  // to keep, so it is discarded and leaves no empty card behind.
  const requestClose = () => {
    // Back is a composer action even before the user types. A newer draft
    // snapshot must not replace the composer while its close flow is active.
    props.onEngaged?.();
    if (collectDraft()) fireAndForget(saveAndClose(), 'email-compose');
    else fireAndForget(deleteDraftAndReset(), 'email-compose');
  };
  const saveAndClose = async () => {
    // Leaving can follow the last keystroke at once: send the edit the
    // autosave still holds now, not on unmount.
    state.flushPending();
    try {
      await state.flushLocal();
    } catch (error) {
      composeContext.notices.reportError(error);
      return;
    }
    props.mobileCompose?.onClose();
  };
  const reloadForRecovery = async () => {
    try {
      await state.flushLocal();
    } catch (error) {
      composeContext.notices.reportError(error);
      return;
    }
    reloadApp('user_recovery');
  };
  onMount(() => props.mobileCompose?.registerClose(requestClose));
  const isMobileCompose = () => props.mobileCompose !== undefined;
  const handBackToThread = (target: 'selected' | 'last') => {
    // An open that is still focusing the reply would take the keyboard back.
    state.cancelPendingFocus();
    const moved = ctx.exitToThread(target);
    // A caret left in the reply would take the next key typed on the message.
    editor()?.blur();
    return moved;
  };
  const leaveReply = () => {
    if (isMobileCompose()) {
      requestClose();
      return true;
    }
    // Move focus back to the message
    handBackToThread('selected');
    if (collectDraft() === null) {
      // Delete draft and close reply
      fireAndForget(deleteDraftAndReset(), 'email-compose');
    }
    return true;
  };
  const composePortalScope = () =>
    isMobileCompose() ? ('local' as const) : undefined;
  // File sharing and editor plugin wiring belong to this view. The controller only
  // needs to know when editor content has changed and requires another save.
  const editorConfig = buildConfig('markdown')
    .withAppLinkResolver(useMacroMentionLinkResolver())
    .namespace('email-base-input-markdown')
    .withMentions({
      onUserMention: state.handleUserMention,
      onDocumentMention: (item) => {
        composeContext.editorFiles.makePublic(item.id);
        scheduleDraftSave();
      },
    })
    .withEmojis()
    .withLinks({ floatingMenu: true, autoLinkMatchMode: 'common-tlds' })
    .withHistory({ timeGap: 400 })
    .withMedia()
    .withCode()
    .withCheckboxToTask()
    .withRestoreFocus()
    .withSelectionData()
    .withFloatingFormatMenu()
    .use(keyboardShortcutsPlugin({ shortcuts: EMAIL_FORMAT_SHORTCUTS }))
    .use(registerToggleAppendedThread)
    .onChange(state.onContentChange)
    // Shift+Tab outdents while there is something to outdent, and otherwise
    // keeps its default so focus moves back to the recipients. A plugin, not
    // onTab, which would drop the builder's tab indentation.
    .use((editor) =>
      editor.registerCommand(
        KEY_TAB_COMMAND,
        (e) => e.shiftKey && !$canOutdentSelection(),
        COMMAND_PRIORITY_CRITICAL
      )
    )
    // Below the editor's menus, which take Escape while open, and above the
    // editor's own blur, which would leave the keyboard on the page. The
    // full-screen phone reply leaves Escape to its dialog.
    .use((editor) =>
      editor.registerCommand(
        KEY_ESCAPE_COMMAND,
        (e) => {
          if (isMobileCompose()) return false;
          e.preventDefault();
          // After the key's editor update, which reading the draft would commit early.
          queueMicrotask(leaveReply);
          return true;
        },
        COMMAND_PRIORITY_LOW
      )
    )
    .withFilePaste({
      onPasteFilesAndDirs: (files, directories) => {
        if (editingDisabled()) return;
        composeContext.editorFiles.uploadEditorFiles({
          editor: editor(),
          sourceId: props.sourceEntityId,
          files,
          directories,
          onUploaded: (ids) => {
            ids.forEach(composeContext.editorFiles.makePublic);
            scheduleDraftSave();
          },
          onVideos: handleAddAttachments,
        });
      },
    });
  if (isIOS || isNativeMobilePlatform()) {
    editorConfig.use(
      iosCursorScrollPlugin({ scrollContainer: state.scrollContainer })
    );
  }
  const markdownHandle = editorConfig.buildHandle();
  setEditor(markdownHandle.lexical);
  // Set up hotkey scope for the compose message component
  const [attachComposeHotkeys, composeHotkeyScope] =
    useHotkeyDOMScope('compose-message');
  useTouchOutsideToDismissKeyboard(() => composeContainerRef);

  onMount(() => {
    if (composeContainerRef) {
      attachComposeHotkeys(composeContainerRef);

      registerHotkey({
        hotkey: 'cmd+enter',
        scopeId: composeHotkeyScope,
        description: 'Send email',
        keyDownHandler: () => {
          sendEmail().catch(composeContext.notices.reportError);
          return true;
        },
        runWithInputFocused: true,
        hotkeyToken: TOKENS.email.send,
        displayPriority: 9,
      });

      registerHotkey({
        hotkey: 'shift+cmd+enter',
        scopeId: composeHotkeyScope,
        description: 'Send and mark done',
        keyDownHandler: () => {
          sendEmail(true).catch(composeContext.notices.reportError);
          return true;
        },
        runWithInputFocused: true,
        hotkeyToken: TOKENS.email.sendAndMarkDone,
        displayPriority: 10,
      });

      registerDraftActionHotkeys({
        scopeId: composeHotkeyScope,
        disabled: editingDisabled,
        discard: () => fireAndForget(deleteDraftAndReset(), 'email-compose'),
        attach: handleAddAttachments,
      });

      const recipients = state.recipients;
      registerCcBccHotkeys({
        scopeId: composeHotkeyScope,
        disabled: recipients.disabled,
        cc: {
          reveal: () => {
            recipients.setShowExpandedRecipients(true);
            recipients.setShowCc(true);
          },
          input: recipients.ccRef,
        },
        bcc: {
          reveal: () => {
            recipients.setShowExpandedRecipients(true);
            recipients.setShowBcc(true);
          },
          input: recipients.bccRef,
        },
      });

      registerHotkey({
        hotkey: 'arrowup',
        scopeId: composeHotkeyScope,
        description: 'Select last message',
        runWithInputFocused: true,
        condition: () => {
          const ed = editor();
          if (!ed) return false;
          const rootEl = ed.getRootElement();
          if (!rootEl || !rootEl.contains(document.activeElement)) return false;
          return ed.read(() => {
            const text = $getRoot().getTextContent();
            return text.trim().length === 0;
          });
        },
        keyDownHandler: () => {
          return handBackToThread('last');
        },
        hotkeyToken: TOKENS.email.previousMessage,
      });

      registerHotkey({
        hotkey: 'escape',
        scopeId: composeHotkeyScope,
        description: 'Close reply',
        keyDownHandler: leaveReply,
        // Let editable fields handle Escape before closing the reply.
        runWithInputFocused: false,
        hotkeyToken: TOKENS.email.cancelReply,
        displayPriority: 8,
      });
    }
  });

  const attachmentViewer = createAttachmentViewer();

  const AttachmentsRow = (rowProps?: { class?: string }) => (
    <Show when={form.attachments.list().length > 0}>
      <div
        class={cn(
          'ph-no-capture shrink-0 flex gap-1 flex-wrap w-full py-2',
          rowProps?.class
        )}
      >
        <For each={form.attachments.list()}>
          {(attachment) => (
            <EmailAttachmentPill
              attachment={{
                fileName:
                  attachment.type === 'local'
                    ? attachment.file.name
                    : attachment.type === 'remote' && attachment.uploadPending
                      ? `${attachment.fileName} — upload unfinished`
                      : attachment.fileName,
                mimeType:
                  attachment.type === 'local'
                    ? attachment.file.type
                    : attachment.type === 'remote'
                      ? attachment.contentType
                      : attachment.mimeType,
              }}
              removable={!editingDisabled()}
              onRemove={() => {
                if (!editingDisabled())
                  fireAndForget(
                    handleRemoveAttachment(attachment),
                    'email-compose'
                  );
              }}
              onClick={attachmentViewer.onClickFor(attachment)}
            />
          )}
        </For>
        <attachmentViewer.Viewer />
      </div>
    </Show>
  );

  const SignatureRow = () => (
    <Show when={signatureHtml()}>
      {(html) => (
        <SignaturePreview
          mobile={composeContext.presentation.isMobile()}
          prepareLinks={composeContext.presentation.prepareSignatureLinks}
          html={html()}
          dismissable={!editingDisabled()}
          onDismiss={() => {
            // Dismissal is composer-local state worth keeping — latch
            // the seed so a draft upgrade can't remount it away.
            props.onEngaged?.();
            setIncludeSignature(false);
          }}
        />
      )}
    </Show>
  );

  const QuoteControls = () => (
    <>
      <Show when={form.replyAppended() && quoteCollapsed()}>
        <div class="shrink-0 flex items-center pt-1" data-corvu-no-drag="">
          <Button
            variant="ghost"
            size="xs"
            class="text-ink-extra-muted hover:text-ink-muted hover:bg-active"
            onClick={(e: MouseEvent) => {
              e.stopPropagation();
              setQuoteCollapsed(false);
              setComposerExpanded(true);
            }}
          >
            <DotsThree class="size-3.5 shrink-0 pointer-events-none" />
            Show {quotedContent()}
          </Button>
        </div>
      </Show>
      <Show
        when={
          props.replyingTo() &&
          // The collapse pill above already covers this state
          !(form.replyAppended() && quoteCollapsed())
        }
      >
        <div
          class="shrink-0 pt-1"
          data-corvu-no-drag=""
          onClick={(e) => e.stopPropagation()}
        >
          <Tooltip label={quoteToggleLabel()}>
            <KToggleButton
              as={Button}
              aria-label={quotedContent()}
              variant="ghost"
              size="icon-sm"
              class="size-5 rounded bg-transparent p-0 text-ink-extra-muted hover:text-ink-muted"
              pressed={form.replyAppended()}
              disabled={editingDisabled()}
              onChange={toggleQuotedText}
            >
              <DotsThree class="size-5 shrink-0" />
            </KToggleButton>
          </Tooltip>
        </div>
      </Show>
    </>
  );

  const discardLabel = () => (savedDraftId() ? 'Delete draft' : 'Discard');

  const AttachButton = () => (
    <Button
      variant="ghost"
      ref={(el) =>
        fileSelector(el, () => ({
          multiple: true,
          nativeUpload: true,
          onSelect: handleAddAttachments,
        }))
      }
      size="icon-md"
      aria-label="Attach"
      tooltip="Attach"
      disabled={editingDisabled()}
    >
      <Paperclip class="size-4 touch:size-6 shrink-0 pointer-events-none" />
    </Button>
  );

  const SyncStatus = () => (
    <DraftSyncStatus
      state={sync.state()}
      busy={sync.busy()}
      error={sync.error()}
      onRetry={sync.retry}
      onReload={() => fireAndForget(reloadForRecovery(), 'email-compose')}
      onKeepEditing={sync.keepEditing}
    />
  );

  return (
    <>
      <Surface
        class={cn(
          'relative flex flex-col flex-1 max-w-full min-h-0',
          isMobileCompose() &&
            'h-full overflow-y-auto overscroll-y-none pb-[max(16px,var(--safe-bottom,0px))]',
          isMobileCompose()
            ? 'rounded-none'
            : props.unframed
              ? 'rounded-lg'
              : 'rounded-xl bg-menu-glass glass-input'
        )}
        style={
          props.unframed ? { 'background-color': 'transparent' } : undefined
        }
        hideBorder={props.unframed}
        // Full-screen mobile compose scrolls the whole surface, not the body.
        data-composer-scroll={isMobileCompose() ? '' : undefined}
        ref={(el) => {
          composeContainerRef = el;
          if (isMobileCompose()) setScrollContainer(el);
        }}
        depth={isMobileCompose() ? 0 : 2}
        solid
      >
        <Show when={state.operationSource}>
          {(source) => (
            <MessageOperationRecovery
              source={source()}
              onReloadDraft={props.onReloadDraft}
            />
          )}
        </Show>
        <Show
          when={
            state.replyType() === 'forward' &&
            props
              .replyingTo()
              ?.attachments.some((attachment) => attachment.reference_url)
          }
        >
          <p class="px-3 py-2 text-sm text-ink-muted" role="status">
            Linked cloud attachments are available in the original Outlook
            message. Share their links from Outlook to include them in this
            forward.{' '}
            <a
              href={
                props
                  .replyingTo()
                  ?.attachments.find((attachment) => attachment.reference_url)
                  ?.reference_url ?? undefined
              }
              target="_blank"
              rel="noopener noreferrer"
              class="underline"
            >
              Open in Outlook
            </a>
          </p>
        </Show>
        <Show when={isMobileCompose()}>
          <MobileReplyToolbar
            onBack={requestClose}
            discard={{
              label: discardLabel(),
              disabled: editingDisabled(),
              onDiscard: () =>
                fireAndForget(deleteDraftAndReset(), 'email-compose'),
            }}
            attachRef={(element) =>
              fileSelector(element, () => ({
                multiple: true,
                nativeUpload: true,
                onSelect: handleAddAttachments,
              }))
            }
            sendDisabled={sendActionDisabled() || sendActionHidden()}
            sendLabel={scheduleActionLabel()}
            sending={isSending()}
            editingDisabled={editingDisabled()}
            onSend={() => sendEmail()}
            scheduleSummary={
              <EmailScheduleSummary
                state={scheduleState()}
                operation={scheduleOperation()}
                onSelectTime={handleSendTimeChange}
                onCancelSchedule={cancelSchedule}
                onCheckStatus={checkScheduleStatus}
              />
            }
            scheduleControl={
              <Show when={composeContext.presentation.scheduleEnabled}>
                <EmailDateSelector
                  mobile
                  compact
                  portalScope={composePortalScope()}
                  state={scheduleState()}
                  selectedTime={selectedSendTime()}
                  onSelectTime={handleSendTimeChange}
                  onOpen={engageFromTimeMenu}
                  onClose={closeTimeMenu}
                  onCancelSchedule={cancelSchedule}
                  operation={scheduleOperation()}
                  disabled={schedulePickerDisabled()}
                />
              </Show>
            }
          />
        </Show>
        <SyncStatus />
        <ReplyEnvelope
          fields={state.recipients}
          values={form.recipients}
          options={props.session.recipientOptions}
          createRecipientSource={composeContext.createRecipientSource}
          inboxes={composeContext.accounts.inboxes}
          activeInboxId={activeInboxId}
          senderEmail={activeInboxEmail}
          onSenderChange={persistDraftOnSenderSwitch}
          subject={form.subject}
          onSubjectChange={(subject) => {
            form.setSubject(subject);
            scheduleDraftSave();
          }}
          showSubject={!!props.isEditingExisting}
          mobile={isMobileCompose}
          portalScope={composePortalScope}
          replyType={state.replyType}
          disabled={editingDisabled}
          recipientError={state.recipientError}
        />
        <div
          class={cn(
            isMobileCompose()
              ? 'relative flex-1 flex flex-col'
              : 'size-full flex flex-col min-h-0',
            state.recipients.showExpandedRecipients() && 'mt-4'
          )}
        >
          <div
            data-composer-scroll={isMobileCompose() ? undefined : ''}
            ref={(el) => {
              if (!isMobileCompose()) setScrollContainer(el);
            }}
            class={cn(
              'relative min-h-8 w-full flex flex-col placeholder:text-ink-placeholder placeholder:opacity-50 px-0 py-1',
              isMobileCompose()
                ? 'max-h-none flex-1 overflow-visible px-4 pt-6 pb-4'
                : cn(
                    'overflow-y-auto mobile:max-h-[calc(32*var(--dvh,1dvh))]',
                    composerExpanded()
                      ? // Cap to the thread viewport (minus composer chrome) so the
                        // recipients row and send bar stay on screen together
                        'max-h-[min(calc(60*var(--dvh,1dvh)),calc(var(--thread-height,9999px)-14rem))]'
                      : 'max-h-56'
                  )
            )}
            onScroll={(e) => {
              if (composerExpanded() || e.currentTarget.scrollTop <= 0) return;
              setComposerExpanded(true);
              // Keep the send bar pinned while the box grows
              requestAnimationFrame(() => {
                bottomBarRef?.scrollIntoView({ block: 'nearest' });
              });
            }}
            onclick={(event) => {
              if (event.target === event.currentTarget) editor()?.focus();
            }}
            use:fileFolderDrop={{
              onDragStart: (valid) => setIsDragging(valid),
              onDragEnd: () => setIsDragging(false),
              onDrop: (files, directories, event) => {
                if (editingDisabled()) return;
                const currentEditor = editor();
                if (!currentEditor || !event) return;
                composeContext.editorFiles.uploadEditorFiles({
                  editor: currentEditor,
                  sourceId: props.sourceEntityId,
                  files,
                  directories,
                  dropEvent: event,
                  onUploaded: (ids) => {
                    setIsDragging(false);
                    ids.forEach(composeContext.editorFiles.makePublic);
                    scheduleDraftSave();
                  },
                  onVideos: handleAddAttachments,
                });
              },
            }}
          >
            <div
              class={cn(
                'absolute size-full inset-0',
                !isDragging() && 'hidden'
              )}
            >
              <FileDropOverlay>Drop file(s) to attach</FileDropOverlay>
            </div>
            <MarkdownShell
              config={editorConfig}
              class={cn(
                // shrink-0: the editor's min-h-8 otherwise lets this capped
                // flex column squeeze its box below its text, and what
                // follows the box is then drawn over the reply.
                'ph-no-capture cursor-text wrap-break-word text-base text-ink h-auto overflow-visible shrink-0',
                // Quoted thread collapses behind the "⋯" pill below
                // (rule lives in LexicalMarkdown/styles.css — Tailwind arbitrary
                // variants turn the underscore in .macro_quote into a space)
                quoteCollapsed() && 'quote-collapsed',
                isDragging() && 'blur'
              )}
              disabled={editingDisabled()}
              placeholder={
                isMobileCompose()
                  ? 'Use `@` to reference files'
                  : `${state.replyType() === 'forward' ? 'Forward' : 'Reply'} — @mention to share or cc people`
              }
              portalScope={isMobileCompose() ? 'local' : 'split'}
              refFn={(el) => props.markdownDomRef?.(el)}
              onConnect={handleEditorConnect}
            />
            <Show when={isMobileCompose()}>
              <AttachmentsRow />
              <SignatureRow />
              {/* The body fills the screen here, so below it is the screen's
                bottom: the controls follow the signature, as on desktop. */}
              <QuoteControls />
              {/* A send time takes the footer, as on desktop. */}
              <Show
                when={
                  footer() &&
                  getScheduleSelection(scheduleState()) === undefined
                }
              >
                <div class="-mx-4 mt-4 border-t border-edge-muted">
                  {footer()}
                </div>
              </Show>
            </Show>
          </div>
          {/* Sending inserts the signature above the quoted thread, so the
            preview stays above the quoted-text controls. */}
          <Show when={!isMobileCompose()}>
            <SignatureRow />
          </Show>
          {/* Quoted-text controls live below the scroll area so they stay
            anchored to the composer bottom instead of scrolling with (and
            floating over) tall content. */}
          <Show when={!isMobileCompose()}>
            <QuoteControls />
          </Show>
          <Show when={!isMobileCompose()}>
            {/* Below the scroll area so quoted email content can never overlap it */}
            <AttachmentsRow class="px-4" />
            {/* Keep the footer intrinsic-height so it cannot overlap the rows above it. */}
            <div
              ref={bottomBarRef}
              class="shrink-0 flex min-w-0 justify-end pt-1.5"
            >
              <div class="flex shrink-0 items-center gap-1">
                <Button
                  variant="ghost"
                  onClick={deleteDraftAndReset}
                  aria-label={discardLabel()}
                  tooltip={discardLabel()}
                  size="icon-md"
                  disabled={editingDisabled()}
                >
                  <Trash class="size-4 touch:size-6 shrink-0 pointer-events-none" />
                </Button>
                <AttachButton />
                <Show when={composeContext.calendarEvents}>
                  <CreateEventButton
                    suggested={proposesMeeting(writtenText())}
                    shortcut="b"
                    disabled={editingDisabled()}
                    onClick={createEvent}
                  />
                </Show>
                <Show
                  when={
                    composeContext.presentation.scheduleEnabled &&
                    !sendActionHidden()
                  }
                >
                  <div class="shrink-0">
                    <EmailDateSelector
                      mobile={false}
                      compact
                      state={scheduleState()}
                      selectedTime={selectedSendTime()}
                      onSelectTime={handleSendTimeChange}
                      onOpen={engageFromTimeMenu}
                      onClose={closeTimeMenu}
                      onCancelSchedule={cancelSchedule}
                      operation={scheduleOperation()}
                      disabled={schedulePickerDisabled()}
                    />
                  </div>
                </Show>
                <SendButton
                  appearance="composer"
                  disabled={sendActionDisabled()}
                  pending={isSending()}
                  hidden={sendActionHidden()}
                  onClick={() => sendEmail()}
                  tooltip={{
                    content: sendUnavailableReason() ?? scheduleActionLabel(),
                    shortcut: sendUnavailableReason() ? undefined : 'cmd+enter',
                  }}
                  aria-label={scheduleActionLabel()}
                />
              </div>
            </div>
          </Show>
        </div>
      </Surface>
      <Show when={!isMobileCompose()}>
        {/* The desktop reply sits in its message card; the bar spans the card's
          padding so it reads as the card's footer, like the standalone
          composer's drawer. */}
        <EmailScheduleBar
          state={scheduleState()}
          operation={scheduleOperation()}
          onSelectTime={handleSendTimeChange}
          onCancelSchedule={cancelSchedule}
          onCheckStatus={checkScheduleStatus}
          class="-mx-4 -mb-4 mt-3 rounded-b-[26.25px] border-t border-edge-muted px-4 py-2 touch:rounded-b-lg mobile:rounded-none"
        />
        {/* A send time takes the card's footer: the host's is hidden beside it. */}
        <Show when={footer()}>
          <div class="-mx-4 -mb-4 mt-3 border-t border-edge-muted [[data-testid=schedule-summary]+&]:hidden">
            {footer()}
          </div>
        </Show>
      </Show>
    </>
  );
}
