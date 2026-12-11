import { useTranslation } from '@app/features/message-translation/message-translation';
import { t } from '@app/lib/i18n';
import { recordEmojiUsage } from '@core/component/Emoji/emojiUsage';
import type {
  MessageActionEvent,
  MessageActionHandler,
} from '@core/messages/types';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import ReplyIcon from '@icon/system/regular/arrow-bend-up-left.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import TaskIcon from '@icon/system/regular/list-checks.svg';
import EditIcon from '@icon/system/regular/pencil-simple.svg';
import AddEmojiIcon from '@icon/system/regular/smiley.svg';
import StarIcon from '@icon/system/regular/sparkle.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { CopyButton, cn, Dropdown, Toolbar } from '@ui';
import {
  type Component,
  createMemo,
  createSignal,
  For,
  type JSX,
  onCleanup,
  onMount,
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
import {
  fitHoverMenuLevel,
  hoverMenuLayout,
  type OverflowableActionId,
} from './hover-menu-layout';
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
};

function ActionButton(props: {
  action: ActionItem;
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
  // A row offering translation shows its timestamp beside the control.
  const translation = useTranslation();
  const showTimestamp = () => props.showTimestamp && !translation.visible();
  const [emojiMenuOpen, setEmojiMenuOpen] = createSignal(false);
  let selectedReplyText: string | undefined;
  let renderedReplyText: string | undefined;

  const [moreMenuOpen, setMoreMenuOpen] = createSignal(false);
  // Held past the menu's close until focus is back on its trigger, so the
  // toolbar can't unmount (pointer elsewhere) and strand focus on the page.
  const [moreMenuHeld, setMoreMenuHeld] = createSignal(false);
  const syncPersistent = () =>
    actionMenuVisibility.setPersistent(emojiMenuOpen() || moreMenuHeld());

  const handleEmojiMenuOpenChange = (isOpen: boolean) => {
    setEmojiMenuOpen(isOpen);
    syncPersistent();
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
      get label() {
        return t('messageActions.task');
      },
      icon: TaskIcon,
      onClick: actions?.onCreateTask,
    },
    {
      id: 'chat',
      get label() {
        return t('messageActions.chatWithAgent');
      },
      icon: StarIcon,
      onClick: actions?.onChat,
    },
  ];
  const otherActions: ActionItem[] = [
    {
      id: 'reply',
      get label() {
        return t('messageActions.reply');
      },
      icon: ReplyIcon,
      onClick: actions?.onReply,
      iconClass: 'size-4',
    },
    {
      id: 'copy-link',
      get label() {
        return t('messageActions.copyLink');
      },
      icon: LinkIcon,
      onClick: actions?.onCopyLink,
      iconClass: 'size-4',
    },
    {
      id: 'copy-message-text',
      get label() {
        return t('messageActions.copyText');
      },
      icon: CopyIcon,
      onClick: actions?.onCopyMessageText,
      iconClass: 'size-4',
    },
    {
      id: 'edit',
      get label() {
        return t('messageActions.edit');
      },
      icon: EditIcon,
      onClick: actions?.onEdit,
      iconClass: 'size-4',
    },
    {
      id: 'delete',
      get label() {
        return t('messageActions.delete');
      },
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

  const [level, setLevel] = createSignal(0);
  const layout = createMemo(() =>
    hoverMenuLayout(level(), QUICK_REACTION_EMOJIS.length)
  );
  const inMenu = (action: ActionItem) =>
    layout().overflow.has(action.id as OverflowableActionId);
  const toolbarCompose = () => visibleCompose.filter((a) => !inMenu(a));
  const toolbarOther = () => visibleOther.filter((a) => !inMenu(a));
  const menuActions = () => visibleActions.filter(inMenu);

  let toolbarRef: HTMLDivElement | undefined;
  let availableWidth = Number.POSITIVE_INFINITY;
  // Steps up one level at a time until the toolbar's own content width fits
  // the room it has. Setting a signal outside an effect updates the DOM
  // synchronously, so this settles before the browser paints.
  const fitToolbar = () => {
    const toolbar = toolbarRef;
    if (!toolbar?.isConnected) return;
    // Probing re-renders the buttons, which would close an open menu and
    // drop keyboard focus from a toolbar button.
    if (moreMenuHeld() || toolbar.contains(document.activeElement)) return;
    setLevel(
      fitHoverMenuLevel((candidate) => {
        setLevel(candidate);
        return toolbar.scrollWidth;
      }, availableWidth)
    );
  };
  onMount(() => {
    if (!toolbarRef) return;
    const observer = new ResizeObserver(fitToolbar);
    observer.observe(toolbarRef);
    onCleanup(() => observer.disconnect());
  });

  return (
    <Show when={hasReactAction() || visibleActions.length > 0}>
      <HoverActions
        class={props.class}
        persistentVisible={emojiMenuOpen() || moreMenuHeld()}
        onAvailableWidth={(width) => {
          availableWidth = width;
          queueMicrotask(fitToolbar);
        }}
        // Grouped rows (the ones carrying the toolbar timestamp) have text at
        // the very top; float the toolbar fully above so it never covers it.
        position={props.showTimestamp ? 'above' : 'straddle'}
      >
        <Toolbar
          ref={toolbarRef}
          size="icon-sm"
          class="max-w-full flex-nowrap"
          onClick={(event) => event.stopPropagation()}
        >
          <Show when={showTimestamp() && layout().timestamp}>
            <Timestamp class="px-1.5 whitespace-nowrap" />
            <Toolbar.Divider />
          </Show>
          <Show when={hasReactAction()}>
            <Toolbar.Group>
              <For
                each={QUICK_REACTION_EMOJIS.slice(0, layout().quickReactions)}
              >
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
                  size: 'icon-sm',
                }}
              />
            </Toolbar.Group>
            <Show when={visibleActions.length > 0}>
              <Toolbar.Divider />
            </Show>
          </Show>

          <Show when={toolbarCompose().length > 0}>
            <Toolbar.Group>
              <For each={toolbarCompose()}>
                {(action) => (
                  <ActionButton
                    action={action}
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
          <Show
            when={
              toolbarCompose().length > 0 &&
              (visibleOther.length > 0 || menuActions().length > 0)
            }
          >
            <Toolbar.Divider />
          </Show>
          <Show when={visibleOther.length > 0 || menuActions().length > 0}>
            <Toolbar.Group>
              <For each={toolbarOther()}>
                {(action) => (
                  <ActionButton
                    action={action}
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
              <Show when={menuActions().length > 0}>
                <Dropdown
                  onOpenChange={(isOpen) => {
                    setMoreMenuOpen(isOpen);
                    if (isOpen) setMoreMenuHeld(true);
                    syncPersistent();
                  }}
                >
                  <Dropdown.Trigger
                    aria-label={t('messageActions.moreActions')}
                    tooltip={{
                      content: t('messageActions.moreActions'),
                      disabled: moreMenuOpen(),
                    }}
                    size="icon-sm"
                    variant="ghost"
                    data-message-action="more"
                  >
                    <DotsThree class="size-4 pointer-events-none" />
                  </Dropdown.Trigger>
                  <Dropdown.Content
                    onCloseAutoFocus={() =>
                      queueMicrotask(() => {
                        setMoreMenuHeld(false);
                        syncPersistent();
                      })
                    }
                  >
                    <For each={menuActions()}>
                      {(action) => (
                        <Dropdown.Item
                          class={
                            action.destructive ? 'text-failure-ink' : undefined
                          }
                          onSelect={() => {
                            fireAndForget(
                              action.onClick?.({ message: message() }),
                              'channel-message-actions'
                            );
                          }}
                        >
                          <span class="flex size-5 shrink-0 items-center justify-center">
                            {renderIcon(action.icon, 'size-4')}
                          </span>
                          {action.label}
                        </Dropdown.Item>
                      )}
                    </For>
                  </Dropdown.Content>
                </Dropdown>
              </Show>
            </Toolbar.Group>
          </Show>
        </Toolbar>
      </HoverActions>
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
