import { t } from '@app/lib/i18n';
import { useMacroMentionLinkResolver } from '@components/app/split-layout/split-router/mention-links';
import { EntityIcon } from '@core/component/EntityIcon';
import { ComposerEditor } from '@core/component/LexicalMarkdown/component/ComposerEditor';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import {
  type MentionPeople,
  mentionPeopleMembers,
} from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention';
import { DragInsertIndicator } from '@core/component/LexicalMarkdown/component/misc/DragInsertIndicator';
import {
  $readItemMentions,
  createDragInsertStore,
  INSERT_DOCUMENT_MENTION_COMMAND,
  TYPE_AT_SYMBOL_COMMAND,
} from '@core/component/LexicalMarkdown/plugins';
import { ACTIONS } from '@core/component/LexicalMarkdown/plugins/actions/actions';
import type { ActionContext } from '@core/component/LexicalMarkdown/plugins/actions/types';
import { singleLineMarkdownTheme } from '@core/component/LexicalMarkdown/theme';
import { createComposerLayout } from '@core/component/LexicalMarkdown/utils/create-composer-layout';
import {
  clearDragInsertPreview,
  insertDocumentMentionAtDragCoordinates,
  updateDragInsertPreviewFromCoordinates,
} from '@core/component/LexicalMarkdown/utils/dragInsertUtils';
import { handleUserMention } from '@core/component/LexicalMarkdown/utils/mentionsUtils';
import { isMacroAgentId } from '@core/constant/macroAgent';
import { isMacroNewId } from '@core/constant/macroNew';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { createMessageComposer } from '@core/messages/create-message-composer';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { IUser } from '@core/user/types';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  chatRuleset,
  handleFileFolderDrop,
  uploadFile,
} from '@core/util/upload';
import type { EntityData } from '@entity';
import AtIcon from '@icon/system/regular/at.svg';
import PaperclipIcon from '@icon/system/regular/paperclip.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import FormatIcon from '@icon/system/regular/text-aa.svg';
import ChartBarIcon from '@phosphor/chart-bar-horizontal.svg';
import GifIcon from '@phosphor/gif.svg';
import type { MessageParent } from '@service-storage/messages';
import { CollapsedInput, ComposerSurface, cn } from '@ui';
import {
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $isTextNode,
  type LexicalEditor,
} from 'lexical';
import {
  type Accessor,
  createMemo,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import {
  DictationFeedback,
  DictationPanel,
} from '../../dictation/components/dictation-controls';
import {
  VoiceMemoFeedback,
  VoiceMemoPanel,
} from '../../dictation/components/voice-memo-controls';
import { createComposerDictation } from '../../dictation/composer-dictation';
import { createComposerVoiceMemo } from '../../dictation/composer-voice-memo';
import type { DictationController } from '../../dictation/core/types';
import type { VoiceMemoController } from '../../dictation/core/voice-memo';
import { useAgentMentionUserTransform } from '../use-agent-mention-users';
import { useMessageBotMentionUsers } from '../use-channel-bot-mention-users';
import { useMessageParticipants } from '../use-message-participants';
import { channelFilePickerAccept } from './accepted-file-types';
import { CollapsedAttachmentPreview } from './CollapsedAttachmentPreview';
import {
  ComposerAddDrawer,
  ComposerAddMenu,
  type ComposerAddMenuGroup,
} from './ComposerAddMenu';
import {
  channelComposerActions,
  createConfiguredChannelMarkdownEditor,
} from './configured-markdown-editor';
import { createCollapsedInputState } from './create-collapsed-input-state';
import { DefaultActions } from './DefaultActions';
import { FormatButtons } from './FormatButtons';
import { Input } from './Input';
import { MicrophoneAction } from './MicrophoneAction';
import type {
  EntityMentionInsertCoordinates,
  InputAttachmentTracker,
  InputCallbacks,
  InputData,
  InputHandle,
  InputPersistenceKey,
  InputSnapshot,
  RestoreSnapshotOptions,
} from './types';
import { isReplyInput } from './types';
import { uploadInputAttachments } from './upload-attachments';
import { clearComposer as clearComposerPreservingFocus } from './utils/clear-composer';
import { entityToDocumentMentionInfo } from './utils/entity-mention';
import type { UploadResult } from './utils/file-helpers';
import { applyInlineFormat, applyNodeFormat } from './utils/formatting';
import { $selectTrailingParagraph } from './utils/select-trailing-paragraph';
import { hasSendableInputContent } from './utils/sendable-content';

/**
 * What the composer offers beyond text, formatting and file attachments.
 * Hosts that carry only those, such as a WhatsApp group, switch the rest off.
 */
type ChannelInputFeatures = {
  /**
   * `@` mentions of people, agents and Macro items, including Ask Macro.
   * `'participants'` offers only the `participants` prop: no agents, items,
   * `@here` or mention tracking (a WhatsApp group's own members).
   */
  mentions: boolean | 'participants';
  /** Creating Macro items from the composer: tasks, documents, polls, forms. */
  createItems: boolean;
  gifs: boolean;
  /** Blocks plain-text hosts can't carry: headings, checklists, tables, math, embeds. */
  richBlocks: boolean;
  attachments: boolean;
  dictation: boolean;
  /**
   * Recording a voice memo from the microphone, attached as a `static/audio`
   * file. Needs `attachments` and Macro's own static uploads; off by default,
   * on for channel messages and thread replies.
   */
  voiceMemos: boolean;
};

const ALL_FEATURES: ChannelInputFeatures = {
  mentions: true,
  createItems: true,
  gifs: true,
  richBlocks: true,
  attachments: true,
  dictation: true,
  voiceMemos: false,
};

/** Slash actions behind each switchable feature. */
const CREATE_ITEM_ACTION_IDS = [
  'task',
  'document',
  'database',
  'database-query',
];
const RICH_BLOCK_ACTION_IDS = [
  'heading1',
  'heading2',
  'heading3',
  'list-check',
  'table',
];

export type ChannelInputProps = InputCallbacks & {
  input: InputData;
  parent?: MessageParent;
  markdownNamespace?: string;
  persistenceKey?: InputPersistenceKey;
  attachmentTracker?: InputAttachmentTracker;
  /**
   * People surfaced in the `@`-mention typeahead. Defaults to the `parent`'s
   * scope: channel participants, CRM teammates, or bounded personal suggestions
   * on documents, projects and calls. An explicit empty list never widens.
   */
  participants?: Accessor<MentionPeople>;
  /** Channel bots surfaced in the `@`-mention typeahead alongside users. */
  bots?: Accessor<IUser[]>;
  /** Handles a failed send while preserving the composer's draft. */
  onSendError?: (error: unknown) => void;
  /** Dismiss the host after Escape has closed inline menus or dictation. */
  onEscape?: () => void;
  onReady?: (handle: InputHandle) => void;
  /** Offers "Start a call" in the add menu; omitted where a call can't start. */
  onStartCall?: () => void;
  /** A call is live in the channel, so the add menu offers to join it. */
  callInProgress?: boolean;
  /** Custom action rows can place the composer's shared add menu. */
  children?: JSX.Element | ((addMenu: JSX.Element) => JSX.Element);
  /** Whether to auto-focus the input on mount. Defaults to `!isTouchDevice()`. */
  autofocus?: boolean;
  /**
   * Render a one-line `CollapsedInput` stand-in until the user clicks it.
   * Defaults to `false`.
   */
  collapsible?: boolean;
  /** Defaults to every feature; calls are offered through `onStartCall`. */
  features?: Partial<ChannelInputFeatures>;
  /** Uploads one picked or dropped file. Defaults to Macro's chat upload. */
  uploadAttachment?: (file: File) => Promise<UploadResult>;
  /** File picker filter. Defaults to the media and documents channels accept. */
  fileAccept?: string;
  /**
   * Drop the composer's own card chrome (rounding, background, shadow) and sit
   * flat on whatever surface hosts it. For composers that already live inside a
   * card, such as a document margin thread, where the composer's card would
   * read as a second box inside the first.
   */
  flat?: boolean;
};

export function ChannelInput(props: ChannelInputProps) {
  const features = (): ChannelInputFeatures => ({
    ...ALL_FEATURES,
    ...props.features,
  });
  const [layout, setLayout] = createSignal<HTMLDivElement>();
  const [scrollContainer, setScrollContainer] = createSignal<HTMLElement>();
  let clearComposer = () => {};
  // Suppresses focus-out handling during clearComposer's iOS blur/refocus
  // cycle, which is not a user-intended blur.
  let isInternalRefocus = false;
  // Assigned once applySnapshot exists. Send clears before the request, so a
  // failure has to put the same draft back into the editor.
  let restoreFailedSend = (_snapshot: InputSnapshot) => {};

  const {
    inputState,
    mentionsTracker,
    attachmentTracker,
    typingTracker,
    onChange,
  } = createMessageComposer({
    input: props.input,
    attachmentTracker: props.attachmentTracker,
    persistenceKey: props.persistenceKey,
    callbacks: props,
    onSendError: props.onSendError,
    clearEditor: () => clearComposer(),
    restoreEditor: (snapshot) => restoreFailedSend(snapshot),
    trackTyping: () => acceptTyping,
    attachFiles: async (files) => {
      if (!features().attachments) return;
      await uploadInputAttachments({
        files,
        tracker: attachmentTracker,
        uploadFile: (file) =>
          props.uploadAttachment?.(file) ??
          uploadFile(file, chatRuleset, { hideProgressIndicator: true }),
      });
    },
  });

  // The editor follows only the draft text, not the rest of the view.
  const draft = createMemo(() => inputState.view().value ?? '');

  const collapsedInput = createCollapsedInputState({
    inputId: () => props.input.id,
    attachFiles: (files) => inputState.commands.attachFiles(files),
  });

  const isCollapsed = () =>
    !!props.collapsible &&
    collapsedInput.isCollapsed() &&
    !dictation.active() &&
    !voiceMemo.active();

  let isEditorConnected = false;
  let acceptTyping = false;
  let pendingRestore:
    | {
        snapshot: InputSnapshot;
        options?: RestoreSnapshotOptions;
      }
    | undefined;
  let pendingFocus: (() => boolean) | undefined;
  // Caret placement requested by a `cursor: 'trailing-paragraph'` restore.
  // Applied on the next programmatic focus rather than at restore time.
  let pendingCursor: RestoreSnapshotOptions['cursor'];

  const applySnapshot = (
    snapshot: InputSnapshot,
    options?: RestoreSnapshotOptions
  ) => {
    acceptTyping = false;
    markdownEditor.controls.setMarkdown(snapshot.value);
    pendingCursor = options?.cursor;
    attachmentTracker.setAttachments(snapshot.attachments);
    // The mentions are those of the text: a draft read back from storage
    // carries none, and the editor finds them as it reads the text.
    mentionsTracker.setMentions(
      lexicalEditor().read(() => $readItemMentions(['database', 'form']))
    );
    if (options?.focus !== false) focusEditorNow();
    queueMicrotask(() => {
      acceptTyping = true;
    });
  };
  restoreFailedSend = (snapshot) => {
    applySnapshot(snapshot, { focus: false });
  };

  const flushPendingRestore = () => {
    const restore = pendingRestore;
    pendingRestore = undefined;
    if (!restore) return;
    queueMicrotask(() => applySnapshot(restore.snapshot, restore.options));
  };

  const focusEditorNow = () => {
    if (pendingCursor === 'trailing-paragraph') {
      pendingCursor = undefined;
      lexicalEditor().update(() => $selectTrailingParagraph());
    }
    markdownEditor.controls.focus();
  };

  const focusEditor = (when: () => boolean = () => true) => {
    if (!when()) return;
    if (!isEditorConnected) {
      pendingFocus = when;
      return;
    }
    focusEditorNow();
  };

  const flushPendingFocus = () => {
    const when = pendingFocus;
    pendingFocus = undefined;
    if (!when) return;
    queueMicrotask(() => {
      if (when()) focusEditorNow();
    });
  };

  // The editor is configured once, at mount.
  const initialFeatures = features();
  const parentBots =
    initialFeatures.mentions !== false && !props.bots && props.parent
      ? useMessageBotMentionUsers(() => props.parent!)
      : () => [];
  const parentParticipants =
    initialFeatures.mentions !== false && !props.participants && props.parent
      ? useMessageParticipants(() => props.parent!)
      : () => [];
  // Connection-prompt behavior for the built-in agents lives in
  // useAgentMentionUserTransform; it decorates only the current directory
  // window or the explicit participant roster.
  const participantsOnly = initialFeatures.mentions === 'participants';
  const mentionUsers = participantsOnly
    ? () => props.participants?.() ?? []
    : () => props.participants?.() ?? parentParticipants();
  const withAgents =
    participantsOnly || initialFeatures.mentions === false
      ? undefined
      : useAgentMentionUserTransform();
  const transformUsers = withAgents
    ? (users: readonly IUser[]) =>
        withAgents([...users, ...(props.bots?.() ?? parentBots())])
    : undefined;

  const groupMentions =
    !participantsOnly && (!props.parent || props.parent.type === 'channel');
  const markdownEditor = createConfiguredChannelMarkdownEditor({
    groupMentions,
    namespace: props.markdownNamespace ?? 'channel-input-markdown',
    resolveAppLink: useMacroMentionLinkResolver(),
    enableMentions: initialFeatures.mentions !== false,
    mentionSources: participantsOnly ? ['users'] : undefined,
    disableMentionTracking: participantsOnly || undefined,
    composerActions: initialFeatures.createItems,
    ignoreActionIds: [
      ...(initialFeatures.createItems ? [] : CREATE_ITEM_ACTION_IDS),
      ...(initialFeatures.richBlocks ? [] : RICH_BLOCK_ACTION_IDS),
      ...(initialFeatures.gifs ? [] : ['gif']),
    ],
    promptBlocks: initialFeatures.richBlocks,
    users: mentionUsers,
    transformUsers,
    scrollContainer,
    onMentionCreate: (mention) => {
      mentionsTracker.onMentionCreate(mention);
    },
    onMentionRemove: (mention) => {
      mentionsTracker.onMentionRemove(mention);
    },
    onChange: (markdown: string) => {
      // A note about the last recording is stale once the draft moves on.
      if (markdown !== (inputState.view().value ?? '')) {
        composerDictation.clearMessage();
        composerVoiceMemo.clearNotice();
      }
      onChange(markdown);
    },
    onEnter: () => {
      if (isTouchDevice()) return false;
      typingTracker.stop();
      fireAndForget(commands.send(), 'channel-input');
      return true;
    },
    sendMessage: () => fireAndForget(commands.send(), 'channel-input'),
    onPasteFilesAndDirs: (files, directories) => {
      if (!features().attachments) return;
      fireAndForget(
        handleFileFolderDrop(files, directories, (entries) =>
          inputState.commands.attachFiles(entries.map((entry) => entry.file))
        ),
        'channel-input'
      );
    },
    onAttachFromDisk: (files) => {
      if (features().attachments) {
        fireAndForget(inputState.commands.attachFiles(files), 'channel-input');
      }
    },
  });
  const markdownHandle = markdownEditor.buildHandle();
  const lexicalEditor = () => markdownHandle.lexical;
  const composerDictation = createComposerDictation(lexicalEditor);
  const dictation: DictationController = {
    ...composerDictation,
    start: () => {
      collapsedInput.expand();
      // One note under the composer at a time: the last attempt's.
      composerVoiceMemo.clearNotice();
      return composerDictation.start();
    },
  };
  // A recording attaches through the same tracker as picked files, so it
  // shows, uploads, sends and restores with the rest of the draft.
  const composerVoiceMemo = createComposerVoiceMemo({
    attach: async (file) => {
      const [staticFileId] = await uploadInputAttachments({
        files: [file],
        tracker: attachmentTracker,
        kind: 'audio',
        // The recording panel reports a failure and offers Retry.
        quiet: true,
        uploadFile: (memo) =>
          uploadFile(memo, () => 'static', { hideProgressIndicator: true }),
      });
      return staticFileId;
    },
    // Pointer users keep typing; on touch, focus would raise the keyboard.
    onFinish: () => {
      if (!isTouchDevice()) focusEditor();
    },
  });
  const voiceMemo: VoiceMemoController = {
    ...composerVoiceMemo,
    // A full draft could never take the recording.
    disabled: () => composerVoiceMemo.disabled() || attachmentTracker.isFull(),
    start: async () => {
      if (attachmentTracker.isFull()) return;
      collapsedInput.expand();
      composerDictation.clearMessage();
      await composerVoiceMemo.start();
    },
  };
  const showVoiceMemo = () =>
    features().attachments &&
    features().voiceMemos &&
    voiceMemo.phase() !== 'unavailable';
  const recordingActive = () => dictation.active() || voiceMemo.active();
  const commands = {
    ...inputState.commands,
    // Keyboard, toolbar, and external handles all share this guard.
    send: async () => (recordingActive() ? false : inputState.commands.send()),
    // A note about a memo (the limit) is stale once it leaves the draft.
    removeAttachment: (
      ...attachment: Parameters<typeof inputState.commands.removeAttachment>
    ) => {
      composerVoiceMemo.clearNotice();
      return inputState.commands.removeAttachment(...attachment);
    },
  };
  // The add menu's actions are the slash menu's, run from the + instead.
  const actionContext: ActionContext = {
    sourceBlockName: groupMentions ? 'channel' : undefined,
  };
  const sendFromAction = () => fireAndForget(commands.send(), 'channel-input');
  const slashAction = (id: string) =>
    [...ACTIONS, ...channelComposerActions(sendFromAction)].find(
      (action) => action.id === id
    );
  const runInEditor = (
    run: (editor: LexicalEditor) => void,
    options: { focus: boolean }
  ) => {
    collapsedInput.expand();
    if (options.focus) focusEditor();
    queueMicrotask(() => run(lexicalEditor()));
  };
  const openMentionTypeahead = (editor: LexicalEditor) => {
    // The typeahead opens at a word start; step past a preceding word.
    editor.update(
      () => {
        if (!$isRangeSelection($getSelection())) $getRoot().selectEnd();
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) return;
        const { anchor } = selection;
        const node = anchor.getNode();
        const previous = $isTextNode(node)
          ? node.getTextContent().slice(anchor.offset - 1, anchor.offset)
          : '';
        if (previous && !/\s/.test(previous)) selection.insertText(' ');
      },
      { discrete: true }
    );
    editor.dispatchCommand(TYPE_AT_SYMBOL_COMMAND, undefined);
  };
  // Whichever Macro the `@macro` typeahead offers: the classic chat reply or
  // the agent-session bot, depending on rollout.
  const macroUser = () =>
    (transformUsers
      ? transformUsers([])
      : mentionPeopleMembers(mentionUsers())
    ).find((user) => isMacroAgentId(user.id) || isMacroNewId(user.id));
  const addMenuGroups = (): ComposerAddMenuGroup[] => {
    const create = (
      id: string,
      label: string,
      icon: JSX.Element
    ): ComposerAddMenuGroup['items'] => {
      const action = slashAction(id);
      if (!action) return [];
      return [
        {
          id,
          label,
          icon,
          onSelect: () =>
            runInEditor((editor) => action.action(editor, actionContext), {
              focus: false,
            }),
        },
      ];
    };
    // The picker opens at the caret, so the editor takes focus first.
    const gif = (): ComposerAddMenuGroup['items'] => {
      const action = slashAction('gif');
      if (!action || !features().gifs) return [];
      return [
        {
          id: 'gif',
          label: t('channelComposer.gif'),
          icon: <GifIcon class="size-5" />,
          onSelect: () =>
            runInEditor((editor) => action.action(editor, actionContext), {
              focus: true,
            }),
          focusesEditor: true,
        },
      ];
    };
    const macro = features().mentions === true ? macroUser() : undefined;
    const startCall = props.onStartCall;
    const callInProgress = !!props.callInProgress;
    return [
      {
        items: [
          ...(features().mentions
            ? [
                {
                  id: 'mention',
                  label: t('channelComposer.mention'),
                  icon: <AtIcon class="size-5" />,
                  hint: '@',
                  onSelect: () =>
                    runInEditor(openMentionTypeahead, { focus: true }),
                  focusesEditor: true,
                },
              ]
            : []),
          ...(isMobile()
            ? [
                {
                  id: 'format-text',
                  label: t('channelComposer.formatText'),
                  icon: <FormatIcon class="size-5" />,
                  onSelect: () => {
                    collapsedInput.expand();
                    focusEditor();
                    commands.toggleFormatRibbon();
                  },
                  focusesEditor: true,
                },
              ]
            : []),
          ...(features().attachments
            ? [
                {
                  id: 'attach',
                  label: t('channelComposer.attachFiles'),
                  icon: <PaperclipIcon class="size-5" />,
                  onSelect: () => collapsedInput.attach(),
                },
              ]
            : []),
          ...gif(),
        ],
      },
      {
        label: t('channelComposer.create'),
        items: !features().createItems
          ? []
          : [
              ...create(
                'task',
                t('channelComposer.newTask'),
                <EntityIcon targetType="task" size="xs" />
              ),
              ...create(
                'poll',
                t('channelComposer.newPoll'),
                <ChartBarIcon class="size-3.5 text-violet" />
              ),
              ...create(
                'form',
                t('channelComposer.newForm'),
                <EntityIcon targetType="form" size="xs" />
              ),
              ...create(
                'document',
                t('channelComposer.newDocument'),
                <EntityIcon targetType="md" size="xs" />
              ),
            ],
      },
      {
        items: [
          ...(macro
            ? [
                {
                  id: 'ask-macro',
                  label: t('channelComposer.askMacro'),
                  icon: <EntityIcon targetType="agent" size="xs" />,
                  hint: '@macro',
                  onSelect: () =>
                    runInEditor(
                      (editor) => {
                        fireAndForget(
                          handleUserMention(macro, {
                            editor,
                            blockName: groupMentions ? 'channel' : undefined,
                          }).then(() =>
                            editor.update(() => {
                              const selection = $getSelection();
                              if ($isRangeSelection(selection))
                                selection.insertText(' ');
                            })
                          ),
                          'channel-input'
                        );
                      },
                      { focus: true }
                    ),
                  focusesEditor: true,
                },
              ]
            : []),
          ...(startCall
            ? [
                {
                  id: 'call',
                  label: callInProgress
                    ? t('channelComposer.joinCall')
                    : t('channelComposer.startCall'),
                  icon: (
                    <PhoneIcon
                      class={cn('size-3.5', callInProgress && 'text-success')}
                    />
                  ),
                  onSelect: startCall,
                },
              ]
            : []),
        ],
      },
    ];
  };
  const [addDrawerOpen, setAddDrawerOpen] = createSignal(false);
  // A host with every add action switched off (a call guest) gets no menu.
  const addMenu = (pill?: boolean) => (
    <Show when={addMenuGroups().some((group) => group.items.length > 0)}>
      <ComposerAddMenu
        groups={addMenuGroups()}
        onOpenDrawer={() => setAddDrawerOpen(true)}
        class={pill ? 'not-touch:light-mode:text-composer-ink' : undefined}
      />
    </Show>
  );

  const { isCompact: oneLineInput } = createComposerLayout(lexicalEditor(), {
    container: layout,
    mode: () =>
      isReplyInput(inputState.view()) ||
      inputState.view().showFormatRibbon ||
      // A memo still uploading under its recording panel is not shown.
      inputState
        .view()
        .attachments?.some(
          (attachment) => !(attachment.kind === 'audio' && attachment.pending)
        )
        ? 'expanded'
        : 'auto',
  });
  const [entityDragInsertStore, setEntityDragInsertStore] =
    createDragInsertStore();

  const isInsideEditorDropBounds = (
    coordinates: EntityMentionInsertCoordinates
  ) => {
    const rect =
      scrollContainer()?.getBoundingClientRect() ??
      lexicalEditor().getRootElement()?.getBoundingClientRect();
    if (!rect) return false;
    return (
      coordinates.clientX >= rect.left &&
      coordinates.clientX <= rect.right &&
      coordinates.clientY >= rect.top &&
      coordinates.clientY <= rect.bottom
    );
  };
  clearComposer = () => {
    isInternalRefocus = true;
    // Emptying the box on send or close is not typing.
    acceptTyping = false;
    queueMicrotask(() => {
      acceptTyping = true;
    });
    try {
      clearComposerPreservingFocus(
        lexicalEditor(),
        markdownEditor.controls.clear
      );
    } finally {
      isInternalRefocus = false;
    }
  };

  const previewEntityMentionInsertion = (
    coordinates: EntityMentionInsertCoordinates
  ) => {
    updateDragInsertPreviewFromCoordinates({
      editor: lexicalEditor(),
      coordinates,
      setState: setEntityDragInsertStore,
      isValidDropTarget: isInsideEditorDropBounds,
    });
  };

  const clearEntityMentionInsertionPreview = () => {
    clearDragInsertPreview(setEntityDragInsertStore);
  };

  // Insert a mention for an entity dragged in from the soup. When the drop
  // happens over editor content, mirror markdown documents by inserting before
  // or after the nearest top-level node; otherwise keep the old append fallback.
  const insertEntityMention = (
    entity: EntityData,
    coordinates?: EntityMentionInsertCoordinates
  ) => {
    clearEntityMentionInsertionPreview();
    const mentionInfo = entityToDocumentMentionInfo(entity);
    if (!mentionInfo) return;

    if (
      !insertDocumentMentionAtDragCoordinates({
        editor: lexicalEditor(),
        coordinates,
        mentionInfo,
        isValidDropTarget: isInsideEditorDropBounds,
      })
    ) {
      const editor = lexicalEditor();
      editor.update(() => {
        $getRoot().selectEnd();
      });
      editor.dispatchCommand(INSERT_DOCUMENT_MENTION_COMMAND, mentionInfo);
    }
    markdownEditor.controls.focus();
  };

  props.onReady?.({
    snapshot: inputState.snapshot,
    clear: () => markdownEditor.controls.clear(),
    focus: (options) => {
      if (options?.when?.() === false) return;
      // A collapsed pill hides the editor; programmatic focus implies intent
      // to type, so expand first.
      collapsedInput.expand();
      focusEditor(options?.when);
    },
    send: commands.send,
    attachFiles: async (files) => {
      if (features().attachments) await inputState.commands.attachFiles(files);
    },
    insertEntityMention,
    previewEntityMentionInsertion,
    clearEntityMentionInsertionPreview,
    restoreSnapshot: (snapshot, options) => {
      if (!isEditorConnected) {
        pendingRestore = { snapshot, options };
        return;
      }
      applySnapshot(snapshot, options);
    },
  });

  const [attach, scopeId] = useHotkeyDOMScope('channel-input-intercept');
  registerHotkey({
    scopeId,
    description: 'block escape from moving up scope',
    hotkey: ['escape'],
    runWithInputFocused: true,
    hide: true,
    keyDownHandler: () => {
      if (dictation.active()) {
        dictation.cancel();
        return true;
      }
      if (voiceMemo.active()) {
        voiceMemo.cancel();
        return true;
      }
      // Block upstream escape handlers when ESC should close inline menus.
      if (markdownEditor.controls.isInlineMenuOpen()) return true;
      if (!props.onEscape) return false;
      // Lexical's blur, as its own Esc does: it also drops the DOM selection,
      // which would otherwise pull focus back when the selection next syncs.
      markdownEditor.lexical.blur();
      props.onEscape();
      return true;
    },
  });

  const renderSurfaceContent = () => {
    return (
      <Input.DropZone
        enabled={features().attachments}
        onDragStart={(valid) => inputState.setIsDraggedOver(valid)}
        onDragEnd={() => inputState.setIsDraggedOver(false)}
      >
        <Input.Layout
          ref={setLayout}
          oneLineInput={oneLineInput()}
          // The opaque panel covers the composer. Not `invisible`: the editor
          // shell transitions all properties, visibility included, so it
          // would stay unfocusable for a frame after the panel closes.
          inert={recordingActive()}
        >
          <Show when={features().attachments}>
            <Input.DropOverlay />
          </Show>
          <Input.Layout.Body>
            <Input.FormatRibbon
              class="overflow-x-auto"
              data-keep-keyboard
              onPointerDown={(event) => event.preventDefault()}
              onMouseDown={(event) => event.preventDefault()}
            >
              <FormatButtons
                selectionState={() => markdownEditor.selection}
                onInlineFormat={(format) =>
                  applyInlineFormat(markdownEditor.lexical, format)
                }
                onNodeFormat={(format) =>
                  applyNodeFormat(markdownEditor.lexical, format)
                }
              />
            </Input.FormatRibbon>
            <Input.Layout.Editor
              ref={setScrollContainer}
              on:click={(event) => {
                if (!isTouchDevice()) {
                  event.stopPropagation();
                  markdownEditor.controls.focus();
                }
              }}
            >
              <Input.Editor>
                <ComposerEditor
                  config={markdownEditor}
                  placeholder={props.input.placeholder}
                  // Another input on this draft (the channel in another
                  // desktop tab) can change it; the shell shows that change
                  // and does not report its own re-export back.
                  value={draft()}
                  autofocus={!isTouchDevice() && (props.autofocus ?? true)}
                  class="text-base"
                  refFn={attach}
                  onConnect={() => {
                    isEditorConnected = true;
                    flushPendingRestore();
                    flushPendingFocus();
                    queueMicrotask(() => {
                      acceptTyping = true;
                    });
                  }}
                />
                <DragInsertIndicator
                  editor={lexicalEditor()}
                  state={entityDragInsertStore}
                  active
                />
              </Input.Editor>
            </Input.Layout.Editor>
            <Show when={features().attachments}>
              <Input.Attachments kind="media" />
              <Input.Attachments kind="audio" />
              <Input.Attachments kind="document" />
            </Show>
          </Input.Layout.Body>
          <Switch>
            <Match when={props.children}>
              {typeof props.children === 'function'
                ? props.children(addMenu())
                : props.children}
            </Match>
            <Match when>
              <DefaultActions
                input={inputState.view()}
                dictation={dictation}
                voiceMemo={voiceMemo}
                showDictation={features().dictation}
                showVoiceMemo={showVoiceMemo()}
                // The collapsed pill carries the + while collapsed; one + at
                // a time, so the menu never anchors to a hidden one.
                addMenu={<Show when={!isCollapsed()}>{addMenu()}</Show>}
              />
            </Match>
          </Switch>
        </Input.Layout>
      </Input.DropZone>
    );
  };

  return (
    <Input.Root
      input={inputState.view()}
      commands={commands}
      // An inline reply's bottom margin spaces it from the thread below; a
      // flat composer's host card already pads it.
      class={cn(props.flat && 'mb-0')}
    >
      <ComposerAddDrawer
        groups={addMenuGroups()}
        getEditor={() => lexicalEditor().getRootElement()}
        open={addDrawerOpen()}
        onOpenChange={setAddDrawerOpen}
      />
      {/* File picker opened from the add menu, collapsed or not. */}
      <input
        ref={collapsedInput.setFilePickerRef}
        type="file"
        class="hidden"
        multiple
        accept={props.fileAccept ?? channelFilePickerAccept()}
        onChange={collapsedInput.onFilePickerChange}
        data-collapsed-input-file-picker
        disabled={!features().attachments}
      />
      <Show when={isCollapsed()}>
        <CollapsedInput
          class="touch:rounded-full touch:island"
          draft={inputState.view().value}
          renderDraft={(draft) => (
            <StaticMarkdown
              markdown={draft()}
              theme={singleLineMarkdownTheme}
              singleLine
            />
          )}
          // Read through the reactive prop — the view freezes the input at
          // mount, but the placeholder can update (e.g. channel name loads).
          placeholder={props.input.placeholder}
          attachmentCount={inputState.view().attachments?.length ?? 0}
          attachmentPreview={
            <CollapsedAttachmentPreview
              attachments={inputState.view().attachments}
            />
          }
          pending={inputState.view().hasPendingAttachments}
          disabled={!hasSendableInputContent(inputState.view())}
          getFocusTarget={() => lexicalEditor().getRootElement()}
          leadingAction={addMenu(true)}
          // The microphone stays one tap away while the composer rests.
          trailingAction={
            <Show when={showVoiceMemo()}>
              <MicrophoneAction
                dictation={dictation}
                memo={voiceMemo}
                showDictation={features().dictation}
                showMemo
              />
            </Show>
          }
          onOpen={collapsedInput.expand}
          onSend={() => fireAndForget(commands.send(), 'channel-input')}
        />
      </Show>
      <Dynamic
        component={props.flat ? 'div' : ComposerSurface}
        onFocusOut={(e: FocusEvent & { currentTarget: HTMLElement }) => {
          const next = e.relatedTarget as Node | null;
          if (next && e.currentTarget.contains(next)) return;
          if (isInternalRefocus) return;
          if (recordingActive()) return;
          collapsedInput.collapse();
        }}
        // `ComposerSurface` stretches itself; a bare div would take its
        // content width inside a centering flex host, such as the margin card.
        class={cn(
          props.flat && 'w-full',
          isCollapsed() && 'hidden',
          !isCollapsed() && 'relative'
        )}
      >
        {renderSurfaceContent()}
        <Show when={features().dictation}>
          <DictationPanel dictation={dictation} />
        </Show>
        <VoiceMemoPanel memo={voiceMemo} />
      </Dynamic>
      <Show
        when={voiceMemo.notice()}
        fallback={
          <Show when={features().dictation}>
            <DictationFeedback dictation={dictation} />
          </Show>
        }
      >
        <VoiceMemoFeedback memo={voiceMemo} />
      </Show>
    </Input.Root>
  );
}
