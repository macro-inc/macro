import { useUserId } from '@core/context/user';
import { useMessageViewerOverride } from '@core/messages/message-transport';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import SmileyIcon from '@icon/system/regular/smiley.svg';
import { Button, cn } from '@ui';
import { createEffect, createSignal, For, Show } from 'solid-js';
import {
  useMessage,
  useMessageActions,
  useMessagePointerReached,
} from './context';
import { EmojiReactionPopover } from './EmojiReactionPopover';
import { ReactionChip } from './ReactionChip';
import { renderIcon } from './render-icon';

/** Longer than a tap, from press to the focus it gives its button. */
const PRESS_FOCUS_MS = 1000;

type ReactionsProps = {
  class?: string;
};

export function Reactions(props: ReactionsProps) {
  const message = useMessage();
  const actions = useMessageActions();
  const accountUserId = useUserId();
  const userId = useMessageViewerOverride() ?? accountUserId;
  const [emojiMenuOpen, setEmojiMenuOpen] = createSignal(false);
  // Hover cards, tooltips and the emoji picker cost more to create than the
  // chips, and a channel opens with many reaction rows on screen. The row
  // mounts them when a mouse reaches its message or focus reaches the row;
  // until then its buttons look and act the same.
  const [activated, setActivated] = createSignal(false);
  const pointerReached = useMessagePointerReached();
  let row: HTMLDivElement | undefined;
  let pressedAt = Number.NEGATIVE_INFINITY;

  const canReact = () => actions?.onReact !== undefined;

  // Both renderings have the same tab stops in the same order, so focus
  // stays on the one at the same position.
  const tabStops = () => [
    ...(row?.querySelectorAll<HTMLElement>('button, [tabindex="0"]') ?? []),
  ];
  const activate = () => {
    if (activated()) return;
    const focused = tabStops().findIndex(
      (stop) => stop === document.activeElement
    );
    setActivated(true);
    if (focused >= 0) tabStops()[focused]?.focus({ preventScroll: true });
  };
  // On the message rather than the row: the mouse reaches a chip after the
  // chip is a hover card's trigger, so its first hover opens the card. A
  // touch never swaps the button it lands on, which would lose the tap.
  createEffect(() => {
    if (pointerReached()) activate();
  });

  const addReactionProps = {
    size: 'icon-sm',
    variant: 'secondary',
    class: 'rounded-full h-7 min-w-7',
    'aria-label': 'Add reaction',
  } as const;

  return (
    <Show when={message().reactions.length > 0}>
      <div
        class={cn(
          'flex flex-row flex-wrap items-center gap-1 mt-0.5 mb-1',
          props.class
        )}
        data-message-reactions-row
        ref={row}
        // A press focuses its button too; replacing the button under the
        // press would lose its click, and the press works on either. A tap
        // moves focus only after the pointer lifts, so focus that soon after
        // a press is the press's own.
        onPointerDown={(event) => {
          pressedAt = event.timeStamp;
        }}
        onFocusIn={(event) => {
          if (event.timeStamp - pressedAt > PRESS_FOCUS_MS) activate();
        }}
      >
        <For each={message().reactions}>
          {(reaction) => {
            const didCurrentUserReact = () =>
              !!userId() && reaction.users.includes(userId()!);

            return (
              <ReactionChip
                emoji={reaction.emoji}
                count={reaction.users.length}
                users={reaction.users}
                names={reaction.names}
                currentUserId={userId() ?? undefined}
                selected={didCurrentUserReact()}
                interactive={canReact()}
                hoverCard={activated()}
                onClick={(event) => {
                  fireAndForget(
                    actions?.onReact?.({
                      message: message(),
                      event,
                      emoji: reaction.emoji,
                    }),
                    'channel-message-actions'
                  );
                }}
              />
            );
          }}
        </For>

        <Show when={canReact() && !isTouchDevice()}>
          <Show
            when={activated()}
            fallback={
              <Button
                {...addReactionProps}
                data-closed=""
                type="button"
                aria-haspopup="dialog"
                aria-expanded={false}
                onClick={(event) => {
                  event.stopPropagation();
                  setActivated(true);
                  setEmojiMenuOpen(true);
                }}
              >
                {renderIcon(SmileyIcon)}
              </Button>
            }
          >
            <EmojiReactionPopover
              placement="top"
              open={emojiMenuOpen()}
              onOpenChange={setEmojiMenuOpen}
              onEmojiSelect={(emoji) => {
                fireAndForget(
                  actions?.onReact?.({
                    message: message(),
                    emoji,
                  }),
                  'channel-message-actions'
                );
              }}
              trigger={renderIcon(SmileyIcon)}
              triggerProps={{
                ...addReactionProps,
                tooltip: 'Add reaction',
                onClick: (e: MouseEvent) => e.stopPropagation(),
              }}
            />
          </Show>
        </Show>
      </div>
    </Show>
  );
}
