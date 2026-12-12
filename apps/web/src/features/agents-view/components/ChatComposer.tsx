import {
  type AgentInputProps,
  isPlainEnter,
} from '@app/features/block-agent/ui/agent-input-props';
import {
  DictationButton,
  DictationFeedback,
  DictationPanel,
} from '@app/features/dictation/components/dictation-controls';
import { createComposerDictation } from '@app/features/dictation/composer-dictation';
import { t } from '@app/lib/i18n';
import { InputProvider } from '@channel/Input/context';
import { Input } from '@channel/Input/Input';
import type { InputAttachmentData, InputCommands } from '@channel/Input/types';
import { getAttachmentKindFromFile } from '@channel/Input/utils/file-helpers';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { preloadAgentFold } from '@core/agent-fold/client';
import { createComposerItemDrop } from '@core/component/AI/primitives/create-composer-item-drop';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import {
  TYPE_AGENT_COMMAND_SYMBOL_COMMAND,
  TYPE_AT_SYMBOL_COMMAND,
  TYPE_SKILL_SYMBOL_COMMAND,
} from '@core/component/LexicalMarkdown/plugins';
import { createComposerLayout } from '@core/component/LexicalMarkdown/utils/create-composer-layout';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useTouchOutsideToDismissKeyboard } from '@core/mobile/useTouchOutsideToDismissKeyboard';
import { fireAndForget } from '@core/util/fireAndForget';
import { handleFileFolderDrop } from '@core/util/upload';
import { $insertReferencedPaste } from '@macro-inc/lexical-core';
import { makeEventListener } from '@solid-primitives/event-listener';
import { createResizeObserver } from '@solid-primitives/resize-observer';
import { Button, ComposerSurface, SendButton } from '@ui';
import { $getRoot, $setSelection } from 'lexical';
import {
  createEffect,
  createSignal,
  type JSX,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { IMAGE_INPUT_WARNING } from '../../block-agent/state/image-input';
import { AgentComposerAddMenu } from '../../block-agent/ui/AgentComposerAddMenu';
import { openComposerTypeahead } from '../../block-agent/ui/open-composer-typeahead';
import { createComposerExpansion } from '../primitives/composer-expansion';
import { MobileComposerAttachments } from './mobile-composer/attachments';
import { MobileComposerControls } from './mobile-composer/controls';
import { MobileComposerDrawer } from './mobile-composer/drawer';
import { MobileComposerEditor } from './mobile-composer/editor';
import { MobileComposerRoot } from './mobile-composer/root';
import { MobileComposerSend } from './mobile-composer/send';

/**
 * The one AI composer: Home, the Agents page, the phone accessory, every agent
 * session (in the Agents page or its own split) and any dialog that starts a
 * session render it. Surfaces differ only through these props, never a fork.
 * It starts on one line and grows with the draft.
 */
export function ChatComposer(props: {
  autoFocus?: boolean;
  collapseOnBlur?: boolean;
  /** Phone accessory geometry, not the Home or session composer. */
  phoneLayout?: boolean;
  /** Portaled controls retain their anchor when focus leaves the composer. */
  controlsOpen?: boolean;
  registerFocus?: (focus: () => void) => void;
  draft: string;
  onDraftChange: (draft: string) => void;
  blockedReason?: string;
  supportsImages?: boolean | null;
  modelName?: string;
  selector: JSX.Element;
  onSend: (prompt: string, attachments: InputAttachmentData[]) => void;
  /** A person or agent picked from the @ menu, by principal id. */
  onMentionUser?: (userId: string) => void;
  session?: AgentInputProps;
  attachments?: InputAttachmentData[];
  onAttachFiles?: (files: File[]) => void;
  onRemoveAttachment?: (attachment: InputAttachmentData) => void;
  drawer?: JSX.Element;
  /** Full new-session views share Home's settings row below the composer. */
  settingsPlacement?: 'inside' | 'below';
  drawerOpen?: boolean;
  placeholder?: string;
}) {
  const attachments = () => props.attachments ?? [];
  const hasContent = () => !!props.draft.trim() || attachments().length > 0;
  const hasPendingAttachments = () =>
    attachments().some((file) => file.pending);
  const hasUnsupportedImages = () =>
    props.supportsImages === false &&
    attachments().some((file) => file.kind === 'image');
  const readOnly = () => !!props.session?.readOnly;
  const canAttach = () => !!props.onAttachFiles && !disabled();
  const attachFiles = (files: File[]) => {
    if (!canAttach() || files.length === 0) return;
    const accepted =
      props.supportsImages === false
        ? files.filter((file) => getAttachmentKindFromFile(file) !== 'image')
        : files;
    if (accepted.length !== files.length) toast.failure(IMAGE_INPUT_WARNING);
    if (accepted.length) props.onAttachFiles?.(accepted);
  };
  const [isDraggedOver, setIsDraggedOver] = createSignal(false);
  const inputCommands: InputCommands = {
    send: async () => false,
    attachFiles: async (files) => attachFiles(files),
    removeAttachment: (attachment) => {
      if (!readOnly()) props.onRemoveAttachment?.(attachment);
    },
    toggleFormatRibbon: () => {},
    close: () => {},
  };
  const [content, setContent] = createSignal<HTMLDivElement>();
  const [layout, setLayout] = createSignal<HTMLDivElement>();
  const [height, setHeight] = createSignal<number>();
  const [addControlsActive, setAddControlsActive] = createSignal(false);
  createResizeObserver(content, (_, element) => {
    // Content held offscreen by a pending Suspense reports 0; pinning that
    // would animate the surface up from nothing once it attaches.
    if (!element.isConnected) return;
    setHeight(element.getBoundingClientRect().height);
  });
  let container: HTMLDivElement | undefined;
  const controlsOpen = () => Boolean(props.controlsOpen || addControlsActive());
  const { focused, hasFocused, collapsed, focus, blur } =
    createComposerExpansion(() => props.collapseOnBlur, controlsOpen);
  createEffect(
    on(controlsOpen, (active, previous) => {
      if (active || !previous) return;
      // A null-target iOS blur can precede the opening click. Reconcile with
      // the DOM only after every control finishes its final focus restoration.
      if (container?.contains(document.activeElement)) focus();
      else blur();
    })
  );
  const drawerOpen = () => props.drawerOpen && !collapsed();
  // Portaled controls own their keyboard and outside-dismissal behavior.
  // The composer's DOM-only boundary must not blur their editor on touchstart.
  useTouchOutsideToDismissKeyboard(() =>
    controlsOpen() ? undefined : container
  );
  const disabled = () =>
    !!props.blockedReason || !!props.session?.disabled || readOnly();
  // The editor reports a host draft back as its own export, which can differ
  // (a code block loses trailing blank lines). Passing that on would rewrite
  // the draft under another composer showing it while someone types there.
  // That covers the export it reports while connecting with the draft, too.
  let hostMarkdown: string | undefined;
  let editorConnected = false;
  const reportDraft = (markdown: string) => {
    if (!editorConnected || markdown === hostMarkdown) return;
    hostMarkdown = undefined;
    props.onDraftChange(markdown);
  };
  const editor = buildConfig('chat')
    .withAppLinkResolver(useMacroMentionLinkResolver())
    .namespace('agents-chat-composer')
    .withMentions({
      showOpenTabs: true,
      block: 'agent',
      onUserMention: (mention) => {
        for (const userId of mention.mentions) props.onMentionUser?.(userId);
      },
    })
    .withEmojis()
    .withLinks({ floatingMenu: true, autoLinkMatchMode: 'common-tlds' })
    .withHistory({ timeGap: 400 })
    .withCode()
    // Focusing the composer without a selection continues the draft.
    .withRestoreFocus('rootEnd')
    .withFilePaste({
      onPasteFilesAndDirs: (files, directories) => {
        fireAndForget(
          handleFileFolderDrop(files, directories, (entries) =>
            attachFiles(entries.map((entry) => entry.file))
          ),
          'agents-view'
        );
      },
    })
    .onEnter((event, markdown) => {
      // On a virtual keyboard Enter is a newline, as in channels; the send
      // button is the only way to submit.
      if (isTouchDevice()) return false;
      if (markdown.trim() || attachments().length > 0) send(markdown);
      // A plain Enter on an empty session draft steers the queued message.
      else if (isPlainEnter(event) && !readOnly() && !dictation.active())
        props.session?.onEnterEmpty?.();
      return true;
    })
    .onFocusLeave({
      onStart: (event) => {
        if (!props.session?.onNavigateUp) return;
        event.preventDefault();
        props.session.onNavigateUp();
      },
      onEnd: () => {},
    })
    .onChange(reportDraft);

  if (props.session) {
    editor.withAgentCommands({
      commands: () => props.session?.commands?.() ?? [],
    });
  } else {
    editor.withSkills();
  }

  const dictation = createComposerDictation(() => editor.lexical);
  const itemDrop = createComposerItemDrop({
    editor: () => editor.lexical,
    enabled: () =>
      !disabled() && !props.session?.readOnly && !dictation.active(),
  });

  const { isCompact } = createComposerLayout(editor.buildHandle().lexical, {
    container: layout,
    mode: () =>
      collapsed()
        ? 'collapsed'
        : isTouchDevice() && (props.collapseOnBlur || focused())
          ? 'expanded'
          : 'auto',
  });

  // Markdown import leaves the selection at the start, and focusing the editor
  // restores it there. After a seeded draft (Ask AI's mentions), put the caret
  // at its end when the editor has focus. Otherwise clear the selection, so
  // the next focus lands at the end (withRestoreFocus('rootEnd')) without this
  // update moving the DOM selection or taking focus.
  const placeCaretAfterDraft = () => {
    const focused = editor.lexical
      .getRootElement()
      ?.contains(document.activeElement);
    editor.lexical.update(() => {
      if (focused) $getRoot().selectEnd();
      else $setSelection(null);
    });
  };

  // Sending clears the editor itself, often inside Lexical's Enter command.
  // Replacing the contents there would commit that update early and freeze
  // the selection the caret update then moves.
  let sending = false;

  // Only host draft changes should replace the editor contents.
  createEffect(
    on(
      () => props.draft,
      (draft) => {
        if (sending || draft === editor.controls.getMarkdown()) return;
        editor.controls.setMarkdown(draft);
        hostMarkdown = editor.controls.getMarkdown();
        placeCaretAfterDraft();
      }
    )
  );

  onMount(() => {
    if (props.collapseOnBlur) {
      makeEventListener(document, 'pointerdown', (event) => {
        if (event.target instanceof Node && !container?.contains(event.target))
          blur();
      });
    }
    props.registerFocus?.(() => editor.controls.focus());
    props.session?.registerFocus?.(() => editor.controls.focus());
    props.session?.registerQuoteInsert?.((text) => {
      if (readOnly()) return;
      editor.lexical.update(() => $insertReferencedPaste(text), {
        discrete: true,
      });
      editor.controls.focus();
    });
    onCleanup(() => {
      props.session?.registerFocus?.(undefined);
      props.session?.registerQuoteInsert?.(undefined);
    });
  });

  const send = (markdown = editor.controls.getMarkdown()) => {
    const prompt = markdown.trim();
    if (
      (!prompt && attachments().length === 0) ||
      hasPendingAttachments() ||
      hasUnsupportedImages() ||
      dictation.active() ||
      disabled()
    )
      return;
    const attached = attachments();
    sending = true;
    props.onDraftChange('');
    sending = false;
    editor.controls.clear();
    props.onSend(prompt, attached);
  };

  const focusEditor = (event: Event) => {
    if (readOnly()) return;
    const target = event.target as HTMLElement | null;
    // Only real controls take the press. The controls rows themselves stretch
    // across the input's bottom edge, so their empty space keeps the editor
    // focused like the rest of the surface.
    if (
      !target ||
      target.closest(
        'button, input, select, textarea, a, [role="button"], [role="combobox"], [role="tab"], [role="slider"]'
      )
    )
      return;
    // Solid delegates events from popups the editor portals out of the
    // composer (the paste viewer) through here; cancelling them blocks
    // selecting their text.
    if (!(event.currentTarget as Node).contains(target)) return;
    // An outside pointer can clear interaction focus without moving DOM focus.
    // Pressing the same editor must still expand it without a new focus event.
    focus();
    if (editor.lexical.getRootElement()?.contains(target)) return;
    event.preventDefault();
    if (event.type === 'pointerdown') editor.controls.focus();
  };

  const openTypeahead = (kind: 'library' | 'skills') =>
    openComposerTypeahead(
      editor.lexical,
      kind === 'library'
        ? TYPE_AT_SYMBOL_COMMAND
        : props.session
          ? TYPE_AGENT_COMMAND_SYMBOL_COMMAND
          : TYPE_SKILL_SYMBOL_COMMAND
    );

  // A session's own placeholder (view-only, a dialog's machine and model)
  // wins everywhere; otherwise phones are too narrow for the full hint.
  const placeholder = () => {
    if (props.session?.placeholder) return props.session.placeholder;
    if (isTouchDevice()) return t('agentsView.messageMacroAi');
    return props.placeholder ?? t('agentsView.composerHint');
  };

  const editorRow = () => (
    <div
      data-composer-scroll
      classList={{
        'max-h-6 overflow-hidden': !!collapsed() && !props.phoneLayout,
        'max-h-9 overflow-hidden': !!collapsed() && !!props.phoneLayout,
        'py-1.5': !!props.phoneLayout,
        'max-h-[min(15rem,30dvh)]': !collapsed(),
      }}
      class="min-w-0 flex-1 self-center overflow-y-auto px-[9.375px] touch:group-data-[phone-composer=true]/composer:!px-2.5 touch:group-data-[phone-composer=true]/composer:!min-h-0 not-touch:group-data-[composer-compact=false]/composer:px-1.5 group-data-[composer-compact=true]/composer:px-0 touch:max-sm:group-data-[composer-compact=true]/composer:min-w-[8.5rem] group-data-[composer-coding=true]/composer:min-h-[58px] touch:group-data-[composer-compact=false]/composer:min-h-18 group-data-[composer-compact=false]/composer:flex-none group-data-[composer-compact=false]/composer:basis-full"
    >
      <MarkdownShell
        class="h-auto min-h-6 text-base leading-6 touch:caret-accent [&_[data-markdown-editable]]:min-h-6 [&_[data-markdown-editable]]:outline-none [&_[data-markdown-editable]>.md-p:first-child]:mt-0 [&_[data-markdown-editable]>.md-p:last-child]:mb-0 [&_[data-markdown-placeholder]]:max-w-full [&_[data-markdown-placeholder]>p]:m-0 [&_[data-markdown-placeholder]>p]:truncate"
        config={editor}
        initialValue={props.draft}
        onConnect={() => {
          itemDrop.onConnect();
          editorConnected = true;
          if (props.draft) placeCaretAfterDraft();
        }}
        disabled={readOnly()}
        placeholder={placeholder()}
        ariaLabel={t('agentsView.messageTheAgent')}
        autofocus={
          !isTouchDevice() &&
          !readOnly() &&
          (props.autoFocus ?? props.session?.autofocus ?? true)
        }
      />
    </div>
  );

  const repositoryDrawer = () => (
    <Show when={props.drawer}>
      <div
        class="composer-drawer"
        data-placement={
          isTouchDevice() && props.settingsPlacement !== 'below'
            ? 'top'
            : 'bottom'
        }
        data-open={drawerOpen() ? '' : undefined}
        aria-hidden={!drawerOpen()}
        inert={!drawerOpen()}
        // The drawer reads as the input's own edge: pressing its empty space
        // keeps the editor focused instead of blurring it (and, on touch,
        // dropping the keyboard), as the surface above does.
        onPointerDown={focusEditor}
        onMouseDown={focusEditor}
      >
        <div class="composer-drawer-inner">
          <div
            class="composer-drawer-content"
            role="group"
            aria-label={t('agentsView.conversationSettings')}
          >
            {props.drawer}
          </div>
        </div>
      </div>
    </Show>
  );

  const attachControl = () => (
    <Input.AttachFilesAction
      accept={null}
      disabled={disabled()}
      trigger={(openFiles, openImages) => (
        <AgentComposerAddMenu
          openFiles={openFiles}
          openImages={openImages}
          imageUnsupportedReason={
            props.supportsImages === false
              ? t('common.imagesUnsupported', {
                  model: props.modelName ?? t('common.selectedModel'),
                })
              : undefined
          }
          openLibrary={() => openTypeahead('library')}
          openSkills={() => openTypeahead('skills')}
          getEditor={() => editor.lexical.getRootElement()}
          session={!!props.session}
          disabled={disabled()}
          onFocusScopeChange={setAddControlsActive}
        />
      )}
    />
  );
  const sendControl = () => (
    <Show
      when={props.session?.busy && props.session.onStop && !hasContent()}
      fallback={
        <Show
          when={props.phoneLayout}
          fallback={
            <SendButton
              appearance="composer"
              class="touch:bg-transparent touch:text-ink touch:data-disabled:bg-transparent"
              aria-label={t('agentsView.send')}
              title={props.blockedReason}
              disabled={
                !hasContent() ||
                hasPendingAttachments() ||
                hasUnsupportedImages() ||
                disabled()
              }
              onClick={() => send()}
            />
          }
        >
          <MobileComposerSend
            blockedReason={props.blockedReason}
            disabled={
              !hasContent() ||
              hasPendingAttachments() ||
              hasUnsupportedImages() ||
              !!disabled()
            }
            onSend={() => send()}
          />
        </Show>
      }
    >
      <Button
        aria-label={t('agentsView.stop')}
        tooltip={t('agentsView.stop')}
        variant="secondary"
        size="icon-md"
        disabled={disabled()}
        onClick={() => props.session?.onStop?.()}
      >
        <div class="size-3.5 rounded-sm bg-current" />
      </Button>
    </Show>
  );
  return (
    <InputProvider
      value={{
        view: () => ({
          mode: 'channel',
          attachments: attachments(),
          isDraggedOver: isDraggedOver(),
          hasPendingAttachments: hasPendingAttachments(),
        }),
        commands: inputCommands,
      }}
    >
      <div
        ref={container}
        data-keep-keyboard
        class="relative w-full min-w-0 touch:rounded-[32px]"
        classList={{
          'touch:island': !props.phoneLayout,
          'opacity-50': readOnly(),
        }}
        onFocusIn={(event) => {
          if (
            !(event.target instanceof Node) ||
            !event.currentTarget.contains(event.target)
          )
            return;
          // Portaled events are not physical focus inside this root. Local
          // controls retain an existing interaction without moving a first tap.
          if (
            event.target instanceof Element &&
            event.target.closest(
              '[data-composer-controls], button, input, select, a'
            )
          ) {
            if (hasFocused()) focus();
            return;
          }
          focus();
          fireAndForget(preloadAgentFold(), 'agents-view');
        }}
        onFocusOut={(event) => {
          // iOS control taps can blur with no relatedTarget before click.
          // Collapse only for a known outside focus or pointer interaction.
          if (
            !(event.target instanceof Node) ||
            !event.currentTarget.contains(event.target)
          )
            return;
          if (
            (event.relatedTarget instanceof Node &&
              !event.currentTarget.contains(event.relatedTarget)) ||
            (event.relatedTarget === null && controlsOpen())
          )
            blur();
        }}
      >
        <Show
          when={props.phoneLayout}
          fallback={
            <>
              <Show
                when={isTouchDevice() && props.settingsPlacement !== 'below'}
              >
                {repositoryDrawer()}
              </Show>
              <ComposerSurface
                ref={itemDrop.ref}
                classList={{
                  'outline-2 outline-accent': itemDrop.isDraggedOver(),
                }}
                as="div"
                data-agent-composer="chat"
                data-composer-expanded={
                  (isTouchDevice() && !collapsed()) || undefined
                }
                class="relative z-10 min-w-0 rounded-[28px] touch:rounded-[32px] transition-[height] duration-200 ease-[cubic-bezier(0.77,0,0.175,1)] motion-reduce:transition-none"
                style={{
                  height: height() === undefined ? undefined : `${height()}px`,
                }}
                onPointerDown={focusEditor}
                onMouseDown={focusEditor}
              >
                <Input.DropZone
                  onDragStart={(valid) =>
                    canAttach() && setIsDraggedOver(valid)
                  }
                  onDragEnd={() => setIsDraggedOver(false)}
                >
                  <Show when={canAttach()}>
                    <Input.DropOverlay
                      class="rounded-[28px] touch:rounded-[32px]"
                      hint={t('agentsView.dropFiles')}
                    />
                  </Show>
                  <div
                    ref={setContent}
                    data-composer-content
                    inert={dictation.active()}
                    classList={{ invisible: dictation.active() }}
                  >
                    <Input.Attachments kind="media" class="pb-0" />
                    <Input.Attachments kind="document" class="pb-0" />
                    {/* Desktop expanded text uses an 18px horizontal inset and 16px
                  top padding; touch keeps the compact row's vertical inset. */}
                    <div
                      ref={setLayout}
                      data-composer-compact={
                        !(props.session && !isTouchDevice()) &&
                        !drawerOpen() &&
                        isCompact()
                      }
                      data-composer-coding={drawerOpen() || undefined}
                      data-composer-collapsed={collapsed() || undefined}
                      class="group/composer flex min-w-0 data-[composer-compact=false]:flex-wrap items-end gap-2 p-[7.5px] pl-3 data-[composer-compact=false]:pb-2.5 data-[composer-compact=false]:px-3 data-[composer-compact=false]:pt-[calc(7.5px_+_(33.75px_-_1.5rem)/2)] not-touch:data-[composer-compact=false]:pt-4 data-[composer-collapsed=true]:h-(--mobile-chrome-button-size) data-[composer-collapsed=true]:items-center data-[composer-collapsed=true]:py-0 data-[composer-collapsed=true]:pl-3.5 data-[composer-collapsed=true]:pr-[9.5px]"
                    >
                      <Show when={props.onAttachFiles}>
                        <div
                          data-composer-controls
                          classList={{ hidden: !!collapsed() }}
                          class="shrink-0 group-data-[composer-compact=false]/composer:order-1"
                        >
                          {attachControl()}
                        </div>
                      </Show>
                      {editorRow()}
                      {/* On a phone's one-line row the controls keep their
                          content width (the model name first) and the draft
                          takes what is left, never less than the whole phone
                          hint ("Message Macro AI", 8.5rem). */}
                      <div
                        data-composer-controls
                        class="order-2 ml-auto flex min-w-0 flex-1 flex-wrap items-center justify-end gap-2 touch:max-sm:group-data-[composer-compact=true]/composer:flex-initial"
                        role="group"
                        aria-label={t('agentsView.composerSettings')}
                      >
                        <Show
                          when={
                            !isTouchDevice() &&
                            props.settingsPlacement !== 'below' &&
                            props.drawer
                          }
                        >
                          <div
                            class="min-w-0 max-w-full"
                            role="group"
                            aria-label={t('agentsView.conversationSettings')}
                            hidden={!drawerOpen()}
                          >
                            {props.drawer}
                          </div>
                        </Show>
                        <div class="flex min-w-0 max-w-full items-center gap-2">
                          <div
                            class={
                              collapsed() || (isTouchDevice() && !hasFocused())
                                ? 'hidden'
                                : 'contents'
                            }
                          >
                            <div class="min-w-0">{props.selector}</div>
                            <DictationButton
                              dictation={dictation}
                              disabled={disabled()}
                            />
                          </div>
                          {sendControl()}
                        </div>
                      </div>
                    </div>
                  </div>
                </Input.DropZone>
                <DictationPanel dictation={dictation} />
              </ComposerSurface>
              <Show when={props.settingsPlacement === 'below'}>
                {repositoryDrawer()}
              </Show>
            </>
          }
        >
          <MobileComposerDrawer open={!!drawerOpen()}>
            {props.drawer}
          </MobileComposerDrawer>
          <MobileComposerRoot
            onSurfaceRef={itemDrop.ref}
            isItemDraggedOver={itemDrop.isDraggedOver()}
            collapsed={!!collapsed()}
            height={height()}
            dictating={dictation.active()}
            canAttach={canAttach()}
            onContentRef={setContent}
            onLayoutRef={setLayout}
            onDragChange={setIsDraggedOver}
            onPointerDown={focusEditor}
            onMouseDown={focusEditor}
          >
            <MobileComposerAttachments>
              <Input.Attachments
                appearance="chips"
                class="gap-1.5 px-2.5 py-0"
              />
            </MobileComposerAttachments>
            <MobileComposerEditor>{editorRow()}</MobileComposerEditor>
            <MobileComposerControls>
              {/* File pickers and portaled menus must survive focus leaving the editor. */}
              <Show when={props.onAttachFiles}>{attachControl()}</Show>
              <div class="ml-auto flex min-w-0 flex-1 items-center justify-end gap-1">
                <div class="min-w-0">{props.selector}</div>
                <DictationButton dictation={dictation} disabled={disabled()} />
                {sendControl()}
              </div>
            </MobileComposerControls>
          </MobileComposerRoot>
          <DictationPanel dictation={dictation} />
        </Show>
        <DictationFeedback dictation={dictation} />
      </div>
    </InputProvider>
  );
}

/** Adapt the session's controls to the same input used for a new Chat. */
export function ChatSessionInput(props: AgentInputProps) {
  const [owned, setOwned] = createSignal(props.initialInput ?? '');
  const controlled = () => props.onDraftChange !== undefined;
  const draft = () => (controlled() ? (props.draft ?? '') : owned());
  const setDraft = (value: string) => {
    if (props.onDraftChange) props.onDraftChange(value);
    else setOwned(value);
  };
  return (
    <ChatComposer
      draft={draft()}
      onDraftChange={setDraft}
      selector={props.modelControl}
      onSend={props.onSend}
      session={props}
      supportsImages={props.supportsImages}
      modelName={props.modelName}
      attachments={props.attachments}
      onAttachFiles={props.onAttachFiles}
      onRemoveAttachment={props.onRemoveAttachment}
    />
  );
}
