import { touchHandler } from '@core/directive/touchHandler';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { idToDisplayName } from '@core/user';
import { tryMacroId } from '@core/user/macroId';
import { Popover } from '@kobalte/core/popover';
import { Button, cn, HoverCard } from '@ui';
import { createSignal, type JSX, Show } from 'solid-js';

type ReactionChipProps = {
  emoji: string;
  count: number;
  users: string[];
  /** Names of reactors outside Macro, by their id in `users`. */
  names?: Record<string, string>;
  currentUserId: string | undefined;
  selected?: boolean;
  interactive?: boolean;
  /**
   * Mount the hover card naming the reactors. Rows mount it once a mouse
   * reaches their message or focus reaches their reactions: a card per chip
   * costs more to create than the chip.
   */
  hoverCard?: boolean;
  onClick?: (event: MouseEvent) => void;
};

/**
 * Format a list of user display names with Oxford comma style.
 * Current user ("You") is always listed first regardless of input order.
 * e.g. "You", "You and Alice", "You, Alice, and Bob"
 * Reactors outside Macro go by their entry in `externalNames`; without one they
 * are counted as other people.
 */
export function formatReactorNames(
  userIds: string[],
  currentUserId: string | undefined,
  externalNames: Record<string, string> = {}
): string {
  if (userIds.length === 0) return '';

  const isNamed = (id: string) =>
    id === currentUserId ||
    externalNames[id] !== undefined ||
    tryMacroId(id) !== undefined;
  const ordered = [
    ...userIds.filter((id) => id === currentUserId),
    ...userIds.filter((id) => id !== currentUserId && isNamed(id)),
  ];
  const others = userIds.filter((id) => !isNamed(id)).length;

  const names = [
    ...ordered.map((id) =>
      id === currentUserId ? 'You' : (externalNames[id] ?? idToDisplayName(id))
    ),
    ...(others === 0
      ? []
      : [others === 1 ? '1 other person' : `${others} other people`]),
  ];

  if (names.length === 1) return names[0]!;
  if (names.length === 2) return `${names[0]} and ${names[1]}`;

  const allButLast = names.slice(0, -1);
  const last = names[names.length - 1];
  return `${allButLast.join(', ')}, and ${last}`;
}

function ReactionTooltipContent(props: {
  users: string[];
  names?: Record<string, string>;
  currentUserId: string | undefined;
  emoji: string;
}): JSX.Element {
  return (
    <span>
      {formatReactorNames(props.users, props.currentUserId, props.names)}{' '}
      reacted with <span class="text-base">{props.emoji}</span>
    </span>
  );
}

export function ReactionChip(props: ReactionChipProps) {
  const [showReactors, setShowReactors] = createSignal(false);
  // The long-press reactors popover mounts on its first long press and then
  // stays, so closing it still animates.
  const [reactorsMounted, setReactorsMounted] = createSignal(false);
  let anchor: HTMLDivElement | undefined;
  // On touch the hover card is only its trigger, so it costs nothing to
  // mount at once.
  const hoverCard = () => props.hoverCard === true || isTouchDevice();

  const reactors = () => (
    <ReactionTooltipContent
      users={props.users}
      names={props.names}
      currentUserId={props.currentUserId}
      emoji={props.emoji}
    />
  );

  const chip = () => (
    <Button
      data-message-reaction-chip
      data-emoji={props.emoji}
      data-user-reacted={props.selected ? '' : undefined}
      aria-pressed={!!props.selected}
      ref={(el) =>
        touchHandler(el, () => ({
          onLongPress: () => {
            setReactorsMounted(true);
            setShowReactors(true);
          },
          stopTouchStartPropagation: true,
        }))
      }
      size="sm"
      variant="secondary"
      appearance={props.selected ? 'bare' : undefined}
      class={cn(
        'flex flex-row items-center h-7 min-w-7 gap-1',
        props.selected &&
          'border-border-secondary bg-accent-bg text-accent aria-pressed:overlay-active not-touch:not-data-disabled:hover:overlay-accent-bg',
        !props.interactive && 'pointer-events-auto'
      )}
      disabled={!props.interactive}
      onClick={(event) => {
        event.stopPropagation();
        props.onClick?.(event);
      }}
    >
      <span class="text-lg leading-0">{props.emoji}</span>
      <Show when={props.count > 1}>
        <span class="text-xs tabular-nums">{props.count}</span>
      </Show>
    </Button>
  );

  // Until the hover card mounts, the chip sits in an element like its
  // trigger, with the same box and tab stop, so mounting it changes nothing.
  return (
    <div ref={anchor}>
      <Show
        when={hoverCard()}
        fallback={
          <div
            data-closed=""
            class="inline-flex items-center"
            role="link"
            tabIndex={0}
          >
            {chip()}
          </div>
        }
      >
        <HoverCard placement="top" content={reactors()}>
          {chip()}
        </HoverCard>
      </Show>
      <Show when={reactorsMounted()}>
        <Popover
          open={showReactors()}
          onOpenChange={setShowReactors}
          placement="top"
          anchorRef={() => anchor}
        >
          <Popover.Portal>
            <Popover.Content class="menu-surface z-modal p-1.5 text-ink-muted text-xs">
              {reactors()}
            </Popover.Content>
          </Popover.Portal>
        </Popover>
      </Show>
    </div>
  );
}
