import type { PortalScope } from '@core/component/ScopedPortal';
import type { ChannelWithParticipants } from '@core/user';
import type { EmailEntity } from '@entity';
import type { EditorType } from '@macro-inc/lexical-core';
import type { HistoryItem } from '@queries/history/history';
import type { LexicalEditor, SerializedEditorState } from 'lexical';
import type { Store } from 'solid-js/store';
import type { MentionPeople } from '../component/menu/MentionsMenu/hooks/useUsersMention';
import type { MentionBucketId } from '../component/menu/MentionsMenu/MentionsMenuController';
import type { createLexicalWrapper } from '../context/LexicalWrapperContext';
import type {
  AgentCommandItem,
  AutoLinkMatchMode,
  createAccessoryStore,
  createDraggableBlockStore,
  createDragInsertStore,
  ItemMention,
  PluginManager,
  SelectionData,
} from '../plugins';
import type { Action } from '../plugins/actions/types';
import type { RestoreFocusDefault } from '../plugins/restore-focus';
import type { TagMentionLifecycle } from '../plugins/tags';
import type { MentionLinkResolver } from '../plugins/text-paste/textPastePlugin';
import type { createMenuOperations } from '../shared/inlineMenu';
import type { UserMentionRecord } from '../utils/mentionsUtils';

export interface ActionsOptions {
  useBlockBoundary?: boolean;
  /** Extra actions to append to the default slash-menu actions. */
  additionalActions?: Action[];
  /** IDs of default actions to hide from the slash menu. */
  ignoreActionIds?: string[];
}

export interface MentionsOptions {
  sources?: MentionBucketId[];
  onRemove?: (mention: ItemMention) => void;
  onCreate?: (mention: ItemMention) => void;
  onUserMention?: (mention: UserMentionRecord) => void;
  onDocumentMention?: (item: HistoryItem | ChannelWithParticipants) => void;
  onEmailMention?: (item: EmailEntity) => void;
  block?: string;
  showOpenTabs?: boolean;
  sourceDocumentId?: string;
  /** Override entity data source (e.g. sandbox data for onboarding). Bypasses quickAccess. */
  entities?: () => import('@core/context/quickAccess').EntityItem[];
  /** Explicit people scope. Undefined uses the personal directory; [] never
   * widens; a conversation's people wait for its members to load. */
  users?: () => MentionPeople | undefined;
  /** Decorate/filter the current window or explicit scope, not a directory catalog. */
  transformUsers?: (
    users: readonly import('@core/user/types').IUser[]
  ) => import('@core/user/types').IUser[];
  /** Skip backend mention tracking (e.g. for sandbox/onboarding). */
  disableMentionTracking?: boolean;
  /** Whether what is typed after `@` names no one, so it stays text and the
   * menu closes, as a search field reads `@example.com`. */
  keepsAsText?: (term: string) => boolean;
}

export interface TagsOptions {
  /** Insert inline tag mentions into the editor document. Defaults to true. */
  insertTags?: boolean;
  /** When set, selecting a tag opens a one-row prompt to apply it to this entity label. */
  applyTargetLabel?: string;
  isApplied?: (tag: TagMentionLifecycle) => boolean;
  onCreate?: (tag: TagMentionLifecycle) => void;
  onRemove?: (tag: TagMentionLifecycle) => void;
  setTags?: (tags: ReadonlySet<TagMentionLifecycle>) => void;
}

export interface AgentCommandsOptions {
  /** Reactive source of the slash commands the connected agent advertises. */
  commands: () => AgentCommandItem[];
}

/** Intentional extension point — no options yet. */
export type EmojisOptions = Record<string, never>;

export interface LinksOptions {
  floatingMenu?: boolean;
  autoLinkMatchMode?: AutoLinkMatchMode;
}

export interface HistoryOptions {
  timeGap?: number;
}

export interface FilePasteOptions {
  onPasteFilesAndDirs: (
    files: FileSystemFileEntry[],
    directories: FileSystemDirectoryEntry[]
  ) => void;
}

export interface MediaDropOptions {
  constrainedMediaDimensions?: { width: number; height: number };
}

export interface MediaOptions {
  fileDrop?: boolean | MediaDropOptions;
}

export interface CodeOptions {
  /** Offer prompt blocks (`/prompt` and the code block type); never in email. */
  promptBlocks?: boolean;
}

export interface FocusLeaveCallbacks {
  /** Called when keyboard focus leaves the start of the editor (e.g. Shift+Tab, ArrowUp) */
  onStart: (e: KeyboardEvent) => void;
  /** Called when keyboard focus leaves the end of the editor (e.g. Tab, ArrowDown) */
  onEnd: (e: KeyboardEvent) => void;
}

/**
 * Basic interaction callbacks that can be registered with .onEnter(myCallback)
 * on the builder.
 */
export interface EditorCallbacks {
  onEnter?: (event: KeyboardEvent, markdown: string) => boolean;
  onEscape?: (event: KeyboardEvent) => boolean;
  onTab?: (event: KeyboardEvent) => boolean;
  onChange?: (markdown: string) => void;
}

/**
 * The controls likely to be needed to by the markdown editor host component.
 */
export interface EditorControls {
  focus: () => void;
  blur: () => void;
  clear: () => void;
  getMarkdown: () => string;
  setMarkdown: (markdown: string) => void;
  getState: () => SerializedEditorState;
  setState: (state: SerializedEditorState) => void;
  getLexical: () => LexicalEditor;
  /** Signal that is true when either the MentionsMenu, EmojiMenu, or ActionMenu is open in this Editor. */
  isInlineMenuOpen: () => boolean;
}

/**
 * Props of an Editor component.
 */
export interface EditorComponentProps {
  /** Controlled Markdown. Host updates do not echo through onChange. */
  value?: string;
  placeholder?: string;
  ariaLabel?: string;
  /** Initialize with markdown text */
  initialValue?: string;
  /** Initialize with a serialized editor state. Takes precedence over initialValue. */
  initialState?: SerializedEditorState;
  disabled?: boolean;
  autofocus?: boolean;
  class?: string;
  portalScope?: PortalScope;
  /**
   * Where the link editor and link preview mount. Unset, the editor mounts in
   * its containing block and the preview on the page.
   */
  linkMenuPortalScope?: PortalScope;
  refFn?: (ref: HTMLDivElement) => void;
  onConnect?: () => void;
}

export interface EditorConfig {
  type: EditorType;
  namespace: string;
  mentions?: MentionsOptions;
  tags?: TagsOptions;
  /** Snippets (`;` menu) follow mentions by default; pass false to opt out. */
  snippets?: false;
  /**
   * Skills (`/` menu) are opt-in for AI markdown areas. Skills share the `/`
   * trigger with the actions slash menu, so this only takes effect when
   * actions are disabled.
   */
  skills?: boolean;
  /**
   * Agent commands (`/` menu) list the slash commands a connected coding
   * agent advertises over ACP — for agent composers. Shares the `/` trigger
   * with the actions and skills menus, so this only takes effect when both
   * are disabled.
   */
  agentCommands?: AgentCommandsOptions;
  emojis?: EmojisOptions;
  links?: LinksOptions;
  resolveAppLink?: MentionLinkResolver;
  history?: HistoryOptions;
  singleLine: boolean;
  handlers: EditorCallbacks;
  media: MediaOptions | false;
  code: CodeOptions | false;
  checkboxToTask: boolean;
  filePaste?: FilePasteOptions;
  /** Where programmatic focus puts the caret when the editor has no selection. */
  restoreFocus: false | RestoreFocusDefault;
  focusLeave?: FocusLeaveCallbacks;
  withIds: boolean;
  selectionData: boolean;
  /**
   * Show a floating format toolbar over the current text selection. Pass
   * `{ extendedInlineFormats: true }` to also offer underline/super/subscript
   * (only for non-Markdown-backed editors).
   */
  floatingFormatMenu: boolean | { extendedInlineFormats?: boolean };
  actions: ActionsOptions | false;
  /** When true, decorator components skip backend fetches (e.g. preview API). */
  skipPreviewFetch: boolean;
  /** Enable drag-to-rearrange handles on top-level blocks. */
  draggableBlocks?: boolean;
}

/** @internal consumed by MarkdownShell; do not access directly */
export interface EditorInternals {
  builderConfig: EditorConfig;
  lexicalWrapper: ReturnType<typeof createLexicalWrapper>;
  editor: LexicalEditor;
  cleanupLexical: () => void;
  isInteractable: () => boolean;
  setIsInteractable: (v: boolean) => void;
  markdownState: () => string;
  actionsMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  mentionsMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  tagsMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  emojisMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  snippetsMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  skillsMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  agentCommandsMenuOps: ReturnType<typeof createMenuOperations> | undefined;
  accessoryStore: ReturnType<typeof createAccessoryStore>[0] | undefined;
  dragInsertStore: ReturnType<typeof createDragInsertStore>[0] | undefined;
  draggableBlockStore:
    | ReturnType<typeof createDraggableBlockStore>[0]
    | undefined;
  fileDropConfig: MediaDropOptions | undefined;
}

export interface EditorHandle {
  controls: EditorControls;
  lexical: LexicalEditor;
  plugins: PluginManager;
  selection?: Store<SelectionData>;
  /** @internal consumed by MarkdownShell component; do not access directly */
  _internal: EditorInternals;
}

/**
 * Minimal interface satisfied by {@link MarkdownConfigBuilder}.
 * `MarkdownShell` accepts this instead of the concrete class to avoid a
 * circular module dependency.
 */
export interface EditorBuilder {
  /** Called once by `<MarkdownShell>` to instantiate reactive state. Can also be called directly for low-level Lexical access. */
  buildHandle(): EditorHandle;
}
