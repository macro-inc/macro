import { recordEmojiUsage } from '@core/component/Emoji/emojiUsage';
import type {
  MessageActionEvent,
  MessageActionHandler,
} from '@core/messages/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import ReplyIcon from '@icon/system/regular/arrow-bend-up-left.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import TaskIcon from '@icon/system/regular/list-checks.svg';
import EditIcon from '@icon/system/regular/pencil-simple.svg';
import AddEmojiIcon from '@icon/system/regular/smiley.svg';
import StarIcon from '@icon/system/regular/sparkle.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { CopyButton, cn, Dropdown, Toolbar } from '@ui';
import {
  type Component,
  createSignal,
  For,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import {
  getRenderedMessageReplyText,
  getSelectedMessageText,
} from './browser-selection';
import {
  useMessage,
  useMessageActionMenuVisibility,
  useMessageActions,
} from './context';
import { EmojiReactionPopover } from './EmojiReactionPopover';
import { HoverActions } from './HoverActions';
import { renderIcon } from './render-icon';
import { Timestamp } from './Timestamp';

const QUICK_REACTION_EMOJIS = ['❤️', '👍', '😂'] as const;

type ActionId =
  | 'reply'
  | 'copy-link'
  | 'copy-message-text'
  | 'create-task'
  | 'chat'
  | 'edit'
  | 'delete';

type ActionItem = {
  id: ActionId;
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>> | string;
  onClick?: MessageActionHandler;
  destructive?: boolean;
  class?: string;
  iconClass?: string;
};

type ActionMenuProps = {
  class?: string;
  /**
   * Lead the toolbar with the message's timestamp. Used by grouped rows,
   * which have no header timestamp of their own.
   */
  showTimestamp?: boolean;
  /**
   * Sit in a narrow card's header row at 24px, after the sender line, rather
   * than float over the row and cover it. Only the reaction picker and Reply
   * stay out; every other action moves into a "More actions" menu so the
   * sender name keeps its room.
   */
  inline?: boolean;
};

const isCopyAction = (action: ActionItem) =>
  action.id === 'copy-link' || action.id === 'copy-message-text';

function ActionButton(props: {
  action: ActionItem;
  size?: 'icon-xs';
  onClick: JSX.EventHandlerUnion<HTMLButtonElement, MouseEvent>;
  onPointerDown?: JSX.EventHandlerUnion<HTMLButtonElement, PointerEvent>;
}) {
  const copy = () => isCopyAction(props.action);
  const icon = () =>
    renderIcon(
      props.action.icon,
      cn(props.action.iconClass, props.action.class)
    );
  return (
    <Dynamic
      component={copy() ? CopyButton : Toolbar.Button}
      {...(copy() ? { as: Toolbar.Button, icon: icon() } : {})}
      aria-label={props.action.label}
      data-message-action={props.action.id}
      onClick={props.onClick}
      onPointerDown={props.onPointerDown}
      tooltip={props.action.label}
      size={props.size}
      class={props.action.class}
    >
      <Show when={!copy()}>{icon()}</Show>
    </Dynamic>
  );
}

function ActionMenuContent(props: ActionMenuProps) {
  const message = useMessage();
  const actions = useMessageActions();
  const actionMenuVisibility = useMessageActionMenuVisibility();
  const [emojiMenuOpen, setEmojiMenuOpen] = createSignal(false);
  const [moreMenuOpen, setMoreMenuOpen] = createSignal(false);
  let selectedReplyText: string | undefined;
  let renderedReplyText: string | undefined;

  const handleEmojiMenuOpenChange = (isOpen: boolean) => {
    setEmojiMenuOpen(isOpen);
    actionMenuVisibility.setPersistent(isOpen || moreMenuOpen());
  };

  let disposed = false;
  onCleanup(() => {
    disposed = true;
    actionMenuVisibility.setPersistent(false);
  });

  const handleReaction = (emoji: string, event?: MessageActionEvent) => {
    fireAndForget(
      actions?.onReact?.({
        message: message(),
        event,
        emoji,
      }),
      'channel-message-actions'
    );
  };

  const hasReactAction = () => actions?.onReact !== undefined;

  const composeActions: ActionItem[] = [
    {
      id: 'create-task',
      label: 'Task',
      icon: TaskIcon,
      onClick: actions?.onCreateTask,
    },
    {
      id: 'chat',
      label: 'Chat with Agent',
      icon: StarIcon,
      onClick: actions?.onChat,
    },
  ];
  const otherActions: ActionItem[] = [
    {
      id: 'reply',
      label: 'Reply',
      icon: ReplyIcon,
      onClick: actions?.onReply,
      iconClass: 'size-4',
    },
    {
      id: 'copy-link',
      label: 'Copy Link',
      icon: LinkIcon,
      onClick: actions?.onCopyLink,
      iconClass: 'size-4',
    },
    {
      id: 'copy-message-text',
      label: 'Copy Text',
      icon: CopyIcon,
      onClick: actions?.onCopyMessageText,
      iconClass: 'size-4',
    },
    {
      id: 'edit',
      label: 'Edit',
      icon: EditIcon,
      onClick: actions?.onEdit,
      iconClass: 'size-4',
    },
    {
      id: 'delete',
      label: 'Delete',
      icon: TrashIcon,
      onClick: actions?.onDelete,
      destructive: true,
      class: 'text-failure-ink',
      iconClass: 'size-4',
    },
  ];

  const visibleCompose = composeActions.filter((item) => item.onClick);
  const visibleOther = otherActions.filter((item) => item.onClick);
  const visibleActions = [...visibleCompose, ...visibleOther];

  // A copy action returns its handler's result so the button can show
  // whether the copy worked; the rest run and forget.
  const runCopyAction = (action: ActionItem, event?: MessageActionEvent) =>
    action.onClick?.({ message: message(), event });

  const runAction = (action: ActionItem, event?: MessageActionEvent) => {
    const target =
      event?.currentTarget instanceof HTMLElement
        ? event.currentTarget
        : undefined;
    let selectedText: string | undefined;
    let renderedText: string | undefined;
    if (action.id === 'reply') {
      selectedText =
        selectedReplyText ??
        (target ? getSelectedMessageText(target, message().id) : undefined);
      renderedText =
        renderedReplyText ??
        (target
          ? getRenderedMessageReplyText(target, message().id)
          : undefined);
    }
    selectedReplyText = undefined;
    renderedReplyText = undefined;
    fireAndForget(
      action.onClick?.({
        message: message(),
        event,
        selectedText,
        renderedText,
      }),
      'channel-message-actions'
    );
  };

  // Reply reads the selection on pointer down, before the click clears it.
  const captureReplyText = (action: ActionItem, event: PointerEvent) => {
    if (action.id !== 'reply' || !(event.currentTarget instanceof HTMLElement))
      return;
    selectedReplyText = getSelectedMessageText(
      event.currentTarget,
      message().id
    );
    renderedReplyText = getRenderedMessageReplyText(
      event.currentTarget,
      message().id
    );
  };

  const actionButton = (action: ActionItem) => (
    <ActionButton
      action={action}
      size={props.inline ? 'icon-xs' : undefined}
      onPointerDown={(event) => captureReplyText(action, event)}
      onClick={(event) =>
        isCopyAction(action)
          ? runCopyAction(action, event)
          : runAction(action, event)
      }
    />
  );

  const reactionPicker = () => (
    <EmojiReactionPopover
      placement="left"
      open={emojiMenuOpen()}
      onOpenChange={handleEmojiMenuOpenChange}
      onEmojiSelect={(emoji) => {
        handleReaction(emoji);
      }}
      trigger={renderIcon(AddEmojiIcon, 'size-4')}
      triggerProps={{
        'aria-label': 'More reactions',
        variant: 'ghost',
        size: props.inline ? 'icon-xs' : 'icon-sm',
      }}
    />
  );

  const buttons = () => (
    <>
      <Show when={hasReactAction()}>
        <Toolbar.Group>
          <For each={QUICK_REACTION_EMOJIS}>
            {(emoji) => (
              <Toolbar.Button
                onClick={(event) => {
                  recordEmojiUsage(emoji);
                  handleReaction(emoji, event);
                }}
                aria-label={`React ${emoji}`}
                data-message-action="react-quick"
                data-emoji={emoji}
              >
                <span class="text-base my-0">{emoji}</span>
              </Toolbar.Button>
            )}
          </For>
          {reactionPicker()}
        </Toolbar.Group>
        <Show when={visibleActions.length > 0}>
          <Toolbar.Divider />
        </Show>
      </Show>

      <Show when={visibleCompose.length > 0}>
        <Toolbar.Group>
          <For each={visibleCompose}>{actionButton}</For>
        </Toolbar.Group>
      </Show>
      <Show when={visibleCompose.length > 0 && visibleOther.length > 0}>
        <Toolbar.Divider />
      </Show>
      <Show when={visibleOther.length > 0}>
        <Toolbar.Group>
          <For each={visibleOther}>{actionButton}</For>
        </Toolbar.Group>
      </Show>
    </>
  );

  const inlineReply = visibleOther.filter((action) => action.id === 'reply');
  const overflowActions = visibleActions.filter(
    (action) => action.id !== 'reply'
  );

  // An action that moves focus (Edit opens its editor) keeps it; otherwise
  // the closing menu hands focus back to its trigger.
  let choseFromMoreMenu = false;
  const handleMoreMenuOpenChange = (isOpen: boolean) => {
    setMoreMenuOpen(isOpen);
    if (!isOpen) return; // released in handleMoreMenuCloseAutoFocus
    choseFromMoreMenu = false;
    actionMenuVisibility.setPersistent(true);
  };
  // Keep the toolbar until the menu has handed focus back: with the pointer
  // gone it would unmount the trigger first and drop focus to the page. The
  // refocused trigger then holds the toolbar open by focus.
  const handleMoreMenuCloseAutoFocus = (event: Event) => {
    if (choseFromMoreMenu) event.preventDefault();
    queueMicrotask(() => {
      // Choosing Edit can unmount the toolbar first; don't pin it back.
      if (disposed) return;
      actionMenuVisibility.setPersistent(moreMenuOpen() || emojiMenuOpen());
    });
  };

  const inlineButtons = () => (
    <>
      <Show when={hasReactAction()}>{reactionPicker()}</Show>
      <For each={inlineReply}>{actionButton}</For>
      <Show when={overflowActions.length > 0}>
        <Dropdown
          open={moreMenuOpen()}
          onOpenChange={handleMoreMenuOpenChange}
          placement="bottom-end"
        >
          <Dropdown.Trigger
            variant="ghost"
            size="icon-xs"
            aria-label="More actions"
            data-message-action="more"
            tooltip="More actions"
          >
            {renderIcon(DotsThreeIcon, 'size-4')}
          </Dropdown.Trigger>
          <Dropdown.Content
            class="min-w-40"
            onCloseAutoFocus={handleMoreMenuCloseAutoFocus}
          >
            <Dropdown.Group>
              <For each={overflowActions}>
                {(action) => {
                  const icon = renderIcon(
                    action.icon,
                    cn('size-4 shrink-0', action.class)
                  );
                  return (
                    <Show
                      when={isCopyAction(action)}
                      fallback={
                        <Dropdown.Item
                          class={action.class}
                          data-message-action={action.id}
                          onSelect={() => {
                            choseFromMoreMenu = true;
                            runAction(action);
                          }}
                        >
                          {icon}
                          <span class="flex-1">{action.label}</span>
                        </Dropdown.Item>
                      }
                    >
                      <Dropdown.CopyItem
                        icon={icon}
                        data-message-action={action.id}
                        onCopy={() => runCopyAction(action)}
                      >
                        <span class="flex-1">{action.label}</span>
                      </Dropdown.CopyItem>
                    </Show>
                  );
                }}
              </For>
            </Dropdown.Group>
          </Dropdown.Content>
        </Dropdown>
      </Show>
    </>
  );

  return (
    <Show when={hasReactAction() || visibleActions.length > 0}>
      <Show
        when={props.inline}
        fallback={
          <HoverActions
            class={props.class}
            persistentVisible={emojiMenuOpen()}
            // Grouped rows (the ones carrying the toolbar timestamp) have text at
            // the very top; float the toolbar fully above so it never covers it.
            position={props.showTimestamp ? 'above' : 'straddle'}
          >
            <Toolbar
              size="icon-sm"
              class="max-w-full flex-wrap"
              onClick={(event) => event.stopPropagation()}
            >
              <Show when={props.showTimestamp}>
                <Timestamp class="px-1.5 whitespace-nowrap" />
                <Toolbar.Divider />
              </Show>
              {buttons()}
            </Toolbar>
          </HoverActions>
        }
      >
        {/* The card is the surface: no floating toolbar frame of its own. */}
        <div
          role="toolbar"
          aria-label="Message actions"
          data-message-hover-actions
          class={cn('flex shrink-0 items-center gap-0.5', props.class)}
          onClick={(event) => event.stopPropagation()}
        >
          {inlineButtons()}
        </div>
      </Show>
    </Show>
  );
}

export function ActionMenu(props: ActionMenuProps) {
  const actionMenuVisibility = useMessageActionMenuVisibility();

  return (
    <Show when={actionMenuVisibility.visible() && !isTouchDevice()}>
      <ActionMenuContent {...props} />
    </Show>
  );
}
