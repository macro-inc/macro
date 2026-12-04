import { t } from '@app/lib/i18n';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { Telemetry } from '@macro-inc/observability';
import type { MessageListItem } from '@service-storage/messages';
import type { Accessor } from 'solid-js';
import type { MessageActions, MessageData } from '../Message';
import { getMessageReplyPreviewTexts } from '../Message/browser-selection';
import { isBotMessage } from '../Thread/utils/message-actions';
import type { MessageSelection } from './create-message-selection';
import type { ThreadListNavigation } from './ThreadList';

const reportMessageActionError = (error: unknown) =>
  Telemetry.error(error, { surface: 'channel-hotkeys' });

type CreateChannelHotkeysOptions = {
  selection: MessageSelection;
  scrollToMessage: ThreadListNavigation['scrollToMessage'];
  messageById: Accessor<Map<string, MessageListItem>>;
  getMessageActions: (message: MessageData) => MessageActions | undefined;
  userId: Accessor<string | undefined>;
  isInputEmpty: Accessor<boolean>;
  isEditing: Accessor<boolean>;
  onOpenFindBar: () => void;
  /** Search, scoped to this channel (Cmd+Shift+F). */
  onOpenProjectSearch?: () => void;
  /** Whether Cmd+Shift+F opens it; otherwise the key does what it did. */
  canOpenProjectSearch?: Accessor<boolean>;
  onGoToBottom: () => void;
  onEscapeToList: () => boolean;
};

export function canReplyToSelectedMessageFromHotkey(input: {
  hasSelection: boolean;
  isEditing: boolean;
}) {
  return input.hasSelection && !input.isEditing;
}
export function canEditSelectedMessageFromHotkey(input: {
  hasSelection: boolean;
  isEditing: boolean;
  isOwnMessage: boolean;
}) {
  return canReplyToSelectedMessageFromHotkey(input) && input.isOwnMessage;
}
export function canDeleteSelectedMessageFromHotkey(input: {
  hasSelection: boolean;
  isEditing: boolean;
  isOwnMessage: boolean;
  isBotMessage: boolean;
}) {
  return (
    canReplyToSelectedMessageFromHotkey(input) &&
    (input.isOwnMessage || input.isBotMessage)
  );
}

export function createChannelHotkeys(options: CreateChannelHotkeysOptions) {
  const [attachMessageList, messageListScope] =
    useHotkeyDOMScope('channel-messages');
  const [attachInput, inputScope] = useHotkeyDOMScope('channel-input');

  let messageListEl: HTMLElement | undefined;
  let inputEl: HTMLElement | undefined;

  const hasSelection = () => !!options.selection.selectedId();
  const canRunSelectionActionHotkeys = () =>
    canReplyToSelectedMessageFromHotkey({
      hasSelection: hasSelection(),
      isEditing: options.isEditing(),
    });

  const getSelectedMessage = () => {
    const id = options.selection.selectedId();
    if (!id) return undefined;
    return options.messageById().get(id);
  };

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'arrowup',
    hotkeyToken: TOKENS.channel.focusPreviousMessage,
    description: 'Previous message',
    keyDownHandler: () => {
      const id = options.selection.selectPrevious();
      if (id) {
        options.scrollToMessage(id, { align: 'auto', userIntent: 'up' });
      }
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'arrowdown',
    hotkeyToken: TOKENS.channel.focusNextMessage,
    description: 'Next message',
    keyDownHandler: () => {
      const id = options.selection.selectNext();
      if (id) {
        options.scrollToMessage(id, { align: 'auto', userIntent: 'down' });
      } else {
        inputEl?.querySelector<HTMLElement>('[contenteditable]')?.focus();
      }
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'shift+g',
    description: 'Go to latest message',
    keyDownHandler: () => {
      options.selection.clear();
      options.onGoToBottom();
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'enter',
    hotkeyToken: TOKENS.channel.replyToMessage,
    description: 'Reply to message',
    condition: canRunSelectionActionHotkeys,
    keyDownHandler: (event) => {
      // Saving an inline edit returns focus to the selected message before
      // Enter is released. Capture browser key-repeat events so that same
      // physical press cannot immediately open the reply input.
      if (event?.repeat) return true;
      const msg = getSelectedMessage();
      if (!msg) return false;
      const actions = options.getMessageActions(msg);
      Promise.resolve(
        actions?.onReply?.({
          message: msg,
          ...getMessageReplyPreviewTexts(msg.id),
        })
      ).catch(reportMessageActionError);
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'e',
    hotkeyToken: TOKENS.channel.editMessage,
    description: 'Edit message',
    condition: () => {
      if (!canRunSelectionActionHotkeys()) return false;
      const msg = getSelectedMessage();
      return canEditSelectedMessageFromHotkey({
        hasSelection: true,
        isEditing: options.isEditing(),
        isOwnMessage: !!msg && msg.sender_id === options.userId(),
      });
    },
    keyDownHandler: () => {
      const msg = getSelectedMessage();
      if (!msg) return false;
      const actions = options.getMessageActions(msg);
      Promise.resolve(actions?.onEdit?.({ message: msg })).catch(
        reportMessageActionError
      );
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'e',
    description: 'Keep edit shortcut on selected message',
    registrationType: 'add',
    hide: true,
    condition: canRunSelectionActionHotkeys,
    // The real edit command runs first when available. A selected incoming
    // message still owns E; otherwise it reaches Home's Mark done shortcut.
    keyDownHandler: () => true,
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'backspace',
    hotkeyToken: TOKENS.channel.deleteMessage,
    description: 'Delete message',
    condition: () => {
      if (!canRunSelectionActionHotkeys()) return false;
      const msg = getSelectedMessage();
      return canDeleteSelectedMessageFromHotkey({
        hasSelection: true,
        isEditing: options.isEditing(),
        isOwnMessage: !!msg && msg.sender_id === options.userId(),
        isBotMessage: !!msg && isBotMessage(msg),
      });
    },
    keyDownHandler: () => {
      const msg = getSelectedMessage();
      if (!msg) return false;
      const actions = options.getMessageActions(msg);
      Promise.resolve(actions?.onDelete?.({ message: msg })).catch(
        reportMessageActionError
      );
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'escape',
    hotkeyToken: TOKENS.channel.clearSelection,
    description: 'Clear selection',
    condition: hasSelection,
    keyDownHandler: () => {
      options.selection.clear();
      return true;
    },
  });

  registerHotkey({
    scopeId: messageListScope,
    hotkey: 'escape',
    description: () => t('commands.returnToList'),
    registrationType: 'add',
    condition: () => !hasSelection(),
    keyDownHandler: options.onEscapeToList,
  });

  registerHotkey({
    scopeId: inputScope,
    hotkey: 'arrowup',
    hotkeyToken: TOKENS.channel.focusPreviousMessage,
    description: 'Select last message',
    runWithInputFocused: true,
    condition: options.isInputEmpty,
    keyDownHandler: () => {
      const id = options.selection.selectPrevious();
      if (id) {
        options.scrollToMessage(id, { align: 'auto', userIntent: 'up' });
        messageListEl?.focus();
      }
      return true;
    },
  });

  for (const scopeId of [messageListScope, inputScope]) {
    registerHotkey({
      scopeId,
      hotkey: 'cmd+f',
      hotkeyToken: TOKENS.channel.findInChannel,
      description: 'Find in channel',
      runWithInputFocused: true,
      keyDownHandler: () => {
        options.onOpenFindBar();
        return true;
      },
    });
    registerHotkey({
      scopeId,
      hotkey: 'shift+cmd+f',
      hotkeyToken: TOKENS.channel.searchInChannel,
      description: 'Search in channel',
      runWithInputFocused: true,
      condition: () => options.canOpenProjectSearch?.() ?? false,
      keyDownHandler: () => {
        if (!options.onOpenProjectSearch) return false;
        options.onOpenProjectSearch();
        return true;
      },
    });
  }

  return {
    messageListScopeId: messageListScope,
    /** Steps focus out of the composer onto the conversation itself. */
    focusMessageList: () => messageListEl?.focus({ preventScroll: true }),
    attachMessageListRef: (el: HTMLElement) => {
      messageListEl = el;
      attachMessageList(el);
    },
    attachInputRef: (el: HTMLElement) => {
      inputEl = el;
      attachInput(el);
    },
  };
}
