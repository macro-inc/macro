import { t } from '@app/lib/i18n';
import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import ArrowDown from '@icon/system/regular/arrow-down.svg?component-solid';
import ArrowUp from '@icon/system/regular/arrow-up.svg?component-solid';
import { Button, cn, Layer } from '@ui';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { columnLeftOf, createPageJump, PANE_EDGE_PX } from './page-jump';

/** How long the button stays after the reader stops scrolling. */
const HIDE_DELAY_MS = 3000;
/** Desktop: its gap from the pane's bottom. */
const DESKTOP_BOTTOM_PX = 8;
/** Touch: its gap above the floating composer and bottom chrome. */
const TOUCH_GAP_PX = 8;
/** How far around the button a resting mouse still brings it up. */
const HOVER_ZONE_PX = 48;

/**
 * A round button at the bottom of a long page with a discussion at its end,
 * against the left edge of the content column. Its arrow follows the way the
 * reader is scrolling: down to the latest message and the composer, or up to
 * the top. It shows while the reader scrolls or rests the mouse near it.
 *
 * Place it inside a positioned box that wraps `scroller`, one per scroll area,
 * so each split gets its own. `column` is the content column it sits beside.
 */
export function PageJumpButton(props: {
  scroller: Accessor<HTMLElement | undefined>;
  column: Accessor<HTMLElement | undefined>;
}) {
  const jump = createPageJump({
    scroller: props.scroller,
    hideDelayMs: HIDE_DELAY_MS,
  });
  const label = () =>
    jump.direction() === 'up'
      ? t('common.scrollToTop')
      : t('common.scrollToBottom');
  const icon = () => (jump.direction() === 'up' ? ArrowUp : ArrowDown);
  const touch = isTouchDevice();
  const hidden = () => !jump.visible();
  const [button, setButton] = createSignal<HTMLDivElement>();
  const [placement, setPlacement] =
    createSignal<ReturnType<typeof columnLeftOf>>();
  let placeNow: (() => void) | undefined;

  // Left of the column, re-placed whenever the pane, the column or the button
  // changes size, when the pane scrolls sideways (a wide Word page), and each
  // time it appears, which catches a column that moved without resizing.
  //
  // A mouse resting within HOVER_ZONE_PX of the button brings it up without
  // scrolling. The zone is measured, not an element, so it never blocks the
  // content under it, and it is only live while the button sits beside the
  // column: held inside a narrow pane, it would lie over the text. It is
  // re-checked from the last pointer position whenever the button moves, so
  // a parked mouse doesn't keep a stale answer.
  createEffect(() => {
    const element = button();
    const column = props.column();
    const pane = element?.offsetParent;
    if (!element || !column || !(pane instanceof HTMLElement)) return;

    let pointer: { x: number; y: number } | undefined;
    const updateNear = () => {
      if (!pointer || !untrack(placement)?.beside) {
        jump.hold('near', false);
        return;
      }
      // The zone stops at the column's edge, so it never reaches the text.
      const box = element.getBoundingClientRect();
      const zoneRight = Math.min(
        box.right + HOVER_ZONE_PX,
        column.getBoundingClientRect().left
      );
      const near =
        pointer.x >= box.left - HOVER_ZONE_PX &&
        pointer.x <= zoneRight &&
        pointer.y >= box.top - HOVER_ZONE_PX &&
        pointer.y <= box.bottom + HOVER_ZONE_PX;
      jump.hold('near', near);
    };
    const place = () => {
      setPlacement(
        columnLeftOf({
          pane: pane.getBoundingClientRect(),
          column: column.getBoundingClientRect(),
          buttonWidth: element.offsetWidth,
        })
      );
      updateNear();
    };
    placeNow = place;

    const sizes = new ResizeObserver(place);
    sizes.observe(pane);
    sizes.observe(column);
    sizes.observe(element);

    const scroller = props.scroller();
    let scrollLeft = scroller?.scrollLeft ?? 0;
    const onScroll = () => {
      if (!scroller || scroller.scrollLeft === scrollLeft) return;
      scrollLeft = scroller.scrollLeft;
      place();
    };
    scroller?.addEventListener('scroll', onScroll, { passive: true });

    const onMove = (event: PointerEvent) => {
      pointer = { x: event.clientX, y: event.clientY };
      updateNear();
    };
    const onLeave = () => {
      pointer = undefined;
      updateNear();
    };
    if (!touch) {
      pane.addEventListener('pointermove', onMove, { passive: true });
      pane.addEventListener('pointerleave', onLeave);
    }

    untrack(place);

    onCleanup(() => {
      placeNow = undefined;
      sizes.disconnect();
      scroller?.removeEventListener('scroll', onScroll);
      pane.removeEventListener('pointermove', onMove);
      pane.removeEventListener('pointerleave', onLeave);
      jump.hold('near', false);
    });
  });

  createEffect(
    on(jump.visible, (visible) => {
      if (visible) placeNow?.();
    })
  );

  const bottom = () =>
    touch ? FloatRegions.hostHeight() + TOUCH_GAP_PX : DESKTOP_BOTTOM_PX;
  // Until the column is measured it waits at the pane's left edge.
  const left = () => placement()?.left ?? PANE_EDGE_PX;

  return (
    <Show when={jump.direction()}>
      <Layer depth={3}>
        {/* Faded rather than removed at rest, so keyboard users can still
            Tab to it; focusing it with the keyboard shows it. */}
        <div
          // Cleared when the button unmounts with the overflow, so the pane
          // listeners and observers above let go of the detached element.
          ref={(element) => {
            setButton(element);
            onCleanup(() => setButton(undefined));
          }}
          data-page-jump
          data-keep-keyboard
          class={cn(
            'absolute z-10 transition-opacity duration-150 motion-reduce:transition-none',
            hidden() && 'pointer-events-none opacity-0'
          )}
          style={{ bottom: `${bottom()}px`, left: `${left()}px` }}
          onPointerEnter={() => jump.hold('hover', true)}
          onPointerLeave={() => jump.hold('hover', false)}
          onFocusIn={(event) =>
            jump.hold(
              'focus',
              event.target instanceof HTMLElement &&
                event.target.matches(':focus-visible')
            )
          }
          onFocusOut={() => jump.hold('focus', false)}
          // Leave focus where it is: a click must not take it from the editor
          // or the composer.
          onMouseDown={(event) => event.preventDefault()}
        >
          <Show
            when={touch}
            fallback={
              <div class="menu-surface rounded-full p-0.5">
                <Button
                  variant="ghost"
                  size="icon-md"
                  aria-label={label()}
                  tooltip={label()}
                  onClick={jump.jump}
                >
                  <Dynamic
                    component={icon()}
                    class="size-4"
                    aria-hidden="true"
                  />
                </Button>
              </div>
            }
          >
            {/* The island finish turns pointer events back on for itself, so
                a faded button has to turn them off again or it still takes
                taps. Tooltips stay off on touch. */}
            <Button
              variant="ghost"
              finish="island"
              size="icon-md"
              aria-label={label()}
              class={hidden() ? 'pointer-events-none' : undefined}
              onClick={jump.jump}
            >
              <Dynamic component={icon()} class="size-4" aria-hidden="true" />
            </Button>
          </Show>
        </div>
      </Layer>
    </Show>
  );
}
