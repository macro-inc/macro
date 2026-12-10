import { ComposerSurface, cn } from '@ui';
import type { JSX } from 'solid-js';
import { createMessageResizeMotion } from './message-resize-motion';

interface MessageCardProps {
  messageId: string | null | undefined;
  isSelected: boolean;
  allowHover: boolean;
  isTouch: boolean;
  aboveSentReply?: boolean;
  /**
   * Click or Enter on the row. Clicks landing on a control inside the card, and
   * clicks and keys inside its reply, are excluded so row activation never
   * fights an inner button or what the user types.
   */
  onActivate?: () => void;
  onSelect?: () => void;
  onHover?: () => void;
  onUnhover?: () => void;
  onFocus?: (element: HTMLElement) => void;
  children: JSX.Element;
}

/**
 * The card every thread message sits in, collapsed or expanded. It owns the
 * chrome and the row-level interactions — selection, hover, focus scrolling —
 * so both content shapes read identically and a single DOM node carries
 * `data-message-body-id` across an expand.
 *
 * Desktop shares the chat composer's rounded surface, soft shadow and dark
 * rim. Hover adds only a faint tint. The selected card uses a lighter 2% ink
 * wash, short of a hovered settings row. Keyboard focus uses a neutral outline.
 * Touch devices retain their existing card and selection treatment.
 */
export function MessageCard(props: MessageCardProps) {
  const motion = createMessageResizeMotion({
    aboveSentReply: () => !!props.aboveSentReply,
  });
  return (
    <div class="shrink-0 flex justify-center w-full">
      <div class="@container/message macro-message-width macro-message-padding mobile:px-0 w-full">
        <ComposerSurface
          ref={motion.setCard}
          as="div"
          class={cn(
            'relative p-4 outline-none',
            props.isTouch && 'rounded-lg bg-surface-1 border border-edge-muted',
            'mobile:rounded-none mobile:border-0 mobile:border-t mobile:bg-transparent mobile:px-4 mobile:ring-0 mobile:shadow-none mobile:focus-visible:bg-hover',
            props.isTouch
              ? props.isSelected
                ? 'z-1 light-mode:shadow-lg light-mode:shadow-drop-shadow dark-mode:ring-1 dark-mode:ring-accent/40'
                : props.allowHover && 'hover:overlay-hover'
              : [
                  'focus-visible:outline-1 focus-visible:outline-ink/20 focus-visible:outline-offset-2',
                  props.isSelected &&
                    'z-1 overlay-[color-mix(in_oklab,var(--color-ink)_2%,transparent)]',
                  !props.isSelected &&
                    props.allowHover &&
                    'hover:overlay-[color-mix(in_srgb,var(--color-ink)_1%,transparent)]',
                ]
          )}
          style={{ '--user-icon-width': '1rem' }}
          data-message-body-id={props.messageId}
          data-selected={props.isSelected ? '' : undefined}
          tabIndex={0}
          onPointerEnter={props.onHover}
          onPointerLeave={props.onUnhover}
          onClick={(e) => {
            // Selection is unconditional: a click that lands on a link or a
            // button inside the card focuses that child, not the card.
            props.onSelect?.();
            if (insideReplyOrControl(e.currentTarget, e.target)) return;
            props.onActivate?.();
          }}
          onKeyDown={(e) => {
            if (e.key !== 'Enter' || !props.onActivate) return;
            if (insideReply(e.currentTarget, e.target)) return;
            e.preventDefault();
            e.stopPropagation();
            props.onActivate();
          }}
          onFocus={(e) => {
            props.onFocus?.(e.currentTarget);
            props.onSelect?.();
          }}
        >
          <div ref={motion.setContent} class="flow-root">
            {props.children}
          </div>
        </ComposerSurface>
      </div>
    </div>
  );
}

// A menu opened from the reply (From, Send later) renders outside the card,
// yet Solid still hands its clicks and keys to the card.
function outsideCard(card: Element, target: EventTarget | null): boolean {
  return target instanceof Node && !card.contains(target);
}

function insideReply(card: Element, target: EventTarget | null): boolean {
  return (
    outsideCard(card, target) ||
    (target instanceof Element && !!target.closest('[data-message-reply]'))
  );
}

function insideReplyOrControl(
  card: Element,
  target: EventTarget | null
): boolean {
  return (
    insideReply(card, target) ||
    (target instanceof Element && !!target.closest('[data-button]'))
  );
}
