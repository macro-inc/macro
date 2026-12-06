import { recordEmojiUsage } from '@core/component/Emoji/emojiUsage';
import type {
  MessageActionEvent,
  MessageActionHandler,
} from '@core/messages/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import ReplyIcon from '@icon/system/regular/arrow-bend-up-left.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import TaskIcon from '@icon/system/regular/list-checks.svg';
import EditIcon from '@icon/system/regular/pencil-simple.svg';
import AddEmojiIcon from '@icon/system/regular/smiley.svg';
import StarIcon from '@icon/system/regular/sparkle.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { type ButtonSize, CopyButton, cn, Toolbar } from '@ui';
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
   * than float over the row and cover it. Quick reactions give their room to
   * the sender name; the picker stays.
   */
  inline?: boolean;
};

function ActionButton(props: {
  action: ActionItem;
  size?: ButtonSize;
  onClick: JSX.EventHandlerUnion<HTMLButtonElement, MouseEvent>;
  onPointerDown?: JSX.EventHandlerUnion<HTMLButtonElement, PointerEvent>;
}) {
  const copy = () =>
    props.action.id === 'copy-link' || props.action.id === 'copy-message-text';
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
  let selectedReplyText: string | undefined;
  let renderedReplyText: string | undefined;

  const handleEmojiMenuOpenChange = (isOpen: boolean) => {
    setEmojiMenuOpen(isOpen);
    actionMenuVisibility.setPersistent(isOpen);
  };

  onCleanup(() => actionMenuVisibility.setPersistent(false));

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

  const buttonSize = (): ButtonSize | undefined =>
    props.inline ? 'icon-xs' : undefined;

  const buttons = () => (
    <>
      <Show when={hasReactAction()}>
        <Toolbar.Group>
          <Show when={!props.inline}>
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
          </Show>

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
              size: buttonSize() ?? 'icon-sm',
            }}
          />
        </Toolbar.Group>
        <Show when={visibleActions.length > 0}>
          <Toolbar.Divider />
        </Show>
      </Show>

      <Show when={visibleCompose.length > 0}>
        <Toolbar.Group>
          <For each={visibleCompose}>
            {(action) => (
              <ActionButton
                action={action}
                size={buttonSize()}
                onClick={(event) => {
                  fireAndForget(
                    action.onClick?.({ message: message(), event }),
                    'channel-message-actions'
                  );
                }}
              />
            )}
          </For>
        </Toolbar.Group>
      </Show>
      <Show when={visibleCompose.length > 0 && visibleOther.length > 0}>
        <Toolbar.Divider />
      </Show>
      <Show when={visibleOther.length > 0}>
        <Toolbar.Group>
          <For each={visibleOther}>
            {(action) => (
              <ActionButton
                action={action}
                size={buttonSize()}
                onPointerDown={(event) => {
                  if (action.id !== 'reply') return;
                  selectedReplyText = getSelectedMessageText(
                    event.currentTarget,
                    message().id
                  );
                  renderedReplyText = getRenderedMessageReplyText(
                    event.currentTarget,
                    message().id
                  );
                }}
                onClick={(event) => {
                  if (
                    action.id === 'copy-link' ||
                    action.id === 'copy-message-text'
                  ) {
                    return action.onClick?.({
                      message: message(),
                      event,
                    });
                  }
                  const selectedText =
                    action.id === 'reply'
                      ? (selectedReplyText ??
                        getSelectedMessageText(
                          event.currentTarget,
                          message().id
                        ))
                      : undefined;
                  selectedReplyText = undefined;
                  const renderedText =
                    action.id === 'reply'
                      ? (renderedReplyText ??
                        getRenderedMessageReplyText(
                          event.currentTarget,
                          message().id
                        ))
                      : undefined;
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
                }}
              />
            )}
          </For>
        </Toolbar.Group>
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
          {buttons()}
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
