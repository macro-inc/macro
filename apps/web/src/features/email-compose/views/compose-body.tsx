import { EmailAttachmentPill } from '@app/features/email-message/components/attachment-pill';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { FileDropOverlay } from '@core/component/FileDropOverlay';
import { MarkdownTextarea } from '@core/component/LexicalMarkdown/component/core/MarkdownTextarea';
import { keyboardShortcutsPlugin } from '@core/component/LexicalMarkdown/plugins/keyboard-shortcuts';
import { isInlineMediaFileName } from '@core/component/LexicalMarkdown/utils/fileUploadUtils';
import { ScrollArea } from '@core/component/ScrollArea';
import { fileFolderDrop } from '@core/directive/fileFolderDrop';
import { Telemetry } from '@macro-inc/observability';
import { cn } from '@ui';
import type { LexicalEditor } from 'lexical';
import {
  type Accessor,
  createEffect,
  createSignal,
  For,
  Match,
  on,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import { createAttachmentViewer } from '../components/attachment-viewer';
import { useCompose } from '../context/compose-context';
import type { DraftFormAttachment } from '../primitives/email-form-state';
import { EMAIL_FORMAT_SHORTCUTS } from '../primitives/format-shortcuts';
import { addUserMentionToCc } from '../primitives/mention-to-cc';

false && fileFolderDrop;

export function ComposeBody(props: {
  debugName?: string;
  inputRef?: (el: HTMLDivElement) => void;
  mobileScrollRef?: Accessor<HTMLElement | undefined>;
  onAddFiles?: (files: File[]) => void;
}) {
  const ctx = useCompose();
  const attachmentViewer = createAttachmentViewer();
  const resolveAppLink = useMacroMentionLinkResolver();

  const [editor, setEditor] = createSignal<LexicalEditor>();
  const [isDragging, setIsDragging] = createSignal<boolean>();

  let bodyDiv!: HTMLDivElement;

  const logComposeBody = (event: string, details?: Record<string, unknown>) => {
    if (!props.debugName) return;
    Telemetry.info(`[ComposeBody] ${event}`, {
      debugName: props.debugName,
      ...details,
    });
  };

  // Outside a split panel there is no sibling to move to, so the key keeps
  // its default and the browser moves focus.
  const leaveBody = (e: KeyboardEvent, direction: 'next' | 'prev') => {
    if (ctx.bodyActions.focusSibling?.(direction)) e.preventDefault();
  };

  let unregisterFormatShortcuts: (() => void) | undefined;
  const captureEditor = (ed: LexicalEditor) => {
    logComposeBody('captureEditor called');
    setEditor(ed);
    ctx.captureEditor(ed);
    unregisterFormatShortcuts?.();
    unregisterFormatShortcuts = keyboardShortcutsPlugin({
      shortcuts: EMAIL_FORMAT_SHORTCUTS,
    })(ed);
  };
  onCleanup(() => unregisterFormatShortcuts?.());

  logComposeBody('mounted', {
    initialHtmlLength: ctx.initialHtml()?.length ?? 0,
    initialMarkdownLength: ctx.initialMarkdown?.()?.length ?? 0,
  });

  onCleanup(() => {
    logComposeBody('unmounted');
  });

  createEffect(
    on(
      () => ctx.initialMarkdown?.(),
      (next, prev) => {
        logComposeBody('initialMarkdown changed', {
          nextLength: next?.length ?? 0,
          previousLength: prev?.length ?? 0,
        });
      },
      { defer: true }
    )
  );

  createEffect(
    on(
      () => ctx.initialHtml(),
      (next, prev) => {
        logComposeBody('initialHtml changed', {
          nextLength: next?.length ?? 0,
          previousLength: prev?.length ?? 0,
        });
      },
      { defer: true }
    )
  );

  return (
    <>
      <div class="size-full min-h-0 sm:max-h-full touch:flex-1 flex flex-col flex-1">
        <div
          class="grow size-full flex flex-col cursor-text placeholder:text-ink-placeholder placeholder:opacity-50 overflow-hidden relative [&_.text-ink-placeholder]:left-0 [&_.text-ink-placeholder>p]:my-0"
          ref={bodyDiv}
          onclick={() => {
            editor()?.focus();
          }}
          use:fileFolderDrop={{
            onDragStart: (valid) => setIsDragging(valid && !ctx.disabled()),
            onDragEnd: () => setIsDragging(false),
            onDrop: (files, dirs, event) => {
              if (ctx.disabled()) return;
              const ed = editor();
              const media =
                ed && event
                  ? files.filter((file) => isInlineMediaFileName(file.name))
                  : [];
              if (ed && media.length > 0) {
                ctx.bodyActions.insertFiles(ed, {
                  files: media,
                  directories: [],
                  dropEvent: event,
                  onVideos: props.onAddFiles,
                });
              }
              const attachments = files.filter((file) => !media.includes(file));
              if (attachments.length === 0 && dirs.length === 0) return;
              ctx.bodyActions.readDroppedFiles(attachments, dirs, (files) =>
                props.onAddFiles?.(files)
              );
            },
          }}
        >
          <div class={cn('absolute inset-0', !isDragging() && 'hidden')}>
            <FileDropOverlay>Drop file(s) to attach</FileDropOverlay>
          </div>

          <ScrollArea.Root class="h-full w-full">
            <ScrollArea.Viewport class="h-full flex-auto">
              <div>
                <MarkdownTextarea
                  resolveAppLink={resolveAppLink}
                  autoLinkMatchMode="common-tlds"
                  floatingFormatMenu
                  domRef={props.inputRef}
                  captureEditor={captureEditor}
                  onInitialized={ctx.onEditorInitialized}
                  scrollRef={props.mobileScrollRef}
                  initialHtml={ctx.initialHtml()}
                  initialValue={ctx.initialMarkdown?.()}
                  class="text-base wrap-break-word text-ink h-auto overflow-visible"
                  editable={() => !ctx.disabled()}
                  placeholder="Use `@` to reference files"
                  onChange={ctx.onContentChange}
                  onUserMention={(mention) => {
                    addUserMentionToCc({
                      mention,
                      recipientOptions: ctx.recipientOptions(),
                      toRecipients: ctx.recipients().to,
                      ccRecipients: ctx.recipients().cc,
                      bccRecipients: ctx.recipients().bcc,
                      onRecipientAdded: ctx.bodyActions.recipientAdded,
                      setCc: (next) => ctx.setRecipients('cc', next),
                    });
                  }}
                  onFocusLeaveStart={(e) => leaveBody(e, 'prev')}
                  onFocusLeaveEnd={(e) => leaveBody(e, 'next')}
                  portalScope="local"
                  onPasteFilesAndDirs={(files, directories) => {
                    if (ctx.disabled()) return;
                    const ed = editor();
                    if (!ed) return;
                    ctx.bodyActions.insertFiles(ed, {
                      files,
                      directories,
                      onVideos: props.onAddFiles,
                    });
                  }}
                />
              </div>
            </ScrollArea.Viewport>
            <ScrollArea.Scrollbar />
          </ScrollArea.Root>
        </div>
        {ctx.signaturePreview?.()}
        <div class="flex flex-wrap items-center gap-2">
          <For each={ctx.attachments()}>
            {(attachment) => (
              <AttachmentItem
                attachment={attachment}
                onOpen={attachmentViewer.onClickFor(attachment)}
              />
            )}
          </For>
        </div>
        <attachmentViewer.Viewer />
      </div>
      <Show when={ctx.validationError('no_message')}>
        {(err) => <div class="text-failure-ink mt-1">{err().message}</div>}
      </Show>
    </>
  );
}

function AttachmentItem(props: {
  attachment: DraftFormAttachment;
  onOpen?: () => void;
}) {
  const ctx = useCompose();

  const handleRemove = () => {
    ctx.onRemoveAttachment(props.attachment);
  };

  return (
    <Switch>
      <Match when={props.attachment.type === 'local' && props.attachment}>
        {(attachment) => (
          <EmailAttachmentPill
            attachment={{
              fileName: attachment().file.name,
              mimeType: attachment().file.type,
            }}
            removable={!ctx.disabled()}
            onRemove={handleRemove}
            onClick={props.onOpen}
          />
        )}
      </Match>
      <Match when={props.attachment.type === 'remote' && props.attachment}>
        {(attachment) => (
          <EmailAttachmentPill
            attachment={{
              fileName: attachment().uploadPending
                ? `${attachment().fileName} — upload unfinished`
                : attachment().fileName,
              mimeType: attachment().contentType,
            }}
            removable={!ctx.disabled()}
            onRemove={handleRemove}
            onClick={props.onOpen}
          />
        )}
      </Match>
      <Match
        when={
          (props.attachment.type === 'forwarded' ||
            props.attachment.type === 'native') &&
          props.attachment
        }
      >
        {(attachment) => (
          <EmailAttachmentPill
            attachment={{
              fileName: attachment().fileName,
              mimeType: attachment().mimeType,
            }}
            removable={!ctx.disabled()}
            onRemove={handleRemove}
            onClick={props.onOpen}
          />
        )}
      </Match>
      <Match when={props.attachment.type === 'document' && props.attachment}>
        {(attachment) => (
          <EmailAttachmentPill
            attachment={{
              fileName: attachment().fileName,
              mimeType: attachment().mimeType,
            }}
            removable={!ctx.disabled()}
            onRemove={handleRemove}
            onClick={props.onOpen}
          />
        )}
      </Match>
    </Switch>
  );
}
