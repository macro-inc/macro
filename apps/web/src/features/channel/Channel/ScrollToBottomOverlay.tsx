import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { MobileDockButton } from '@components/app/mobile/MobileDockButton';
import { MobileDockIsland } from '@components/app/mobile/MobileDockIsland';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import ArrowDown from '@icon/system/regular/arrow-down.svg?component-solid';
import { Layer } from '@ui';
import { type Accessor, Show } from 'solid-js';
import type { ThreadListScrollState } from './ThreadList';

export function shouldShowScrollToBottomButton(
  state: ThreadListScrollState | undefined,
  touch: boolean
): boolean {
  if (!state?.didInitialScroll || state.isNearBottom) return false;
  return (
    touch ||
    (state.isScrollingDown && state.distanceFromBottom > state.viewportSize)
  );
}

type ScrollToBottomOverlayProps = {
  scrollState: Accessor<ThreadListScrollState | undefined>;
  onScrollToBottom: (behavior?: ScrollBehavior) => void;
  /**
   * The list's end inset on touch: the button sits 16px above it, level with
   * the unread pill. Without one it sits 12px above the dock.
   */
  bottomInset?: number;
  /** Desktop pill's distance from the top, below a pinned banner. */
  desktopTop?: number;
};

export function ScrollToBottomOverlay(props: ScrollToBottomOverlayProps) {
  const bottom = () =>
    props.bottomInset === undefined
      ? FloatRegions.hostHeight() + 12
      : props.bottomInset + 16;

  return (
    <Show
      when={shouldShowScrollToBottomButton(
        props.scrollState(),
        isTouchDevice()
      )}
    >
      <Layer depth={3}>
        <Show
          when={isTouchDevice()}
          fallback={
            <button
              type="button"
              class="absolute left-1/2 -translate-x-1/2 z-10 rounded-full px-3 py-1.5 text-xs bg-surface border border-edge-muted shadow-lg not-touch:hover:overlay-hover not-touch:active:overlay-active"
              style={{ top: `${props.desktopTop ?? 16}px` }}
              onClick={() => {
                props.onScrollToBottom();
              }}
            >
              Scroll to bottom
            </button>
          }
        >
          <div
            data-scroll-to-bottom
            class="absolute z-10 right-(--mobile-chrome-gutter)"
            style={{ bottom: `${bottom()}px` }}
          >
            <MobileDockIsland>
              <MobileDockButton
                icon={ArrowDown}
                ariaLabel="Jump to latest"
                data-keep-keyboard
                onClick={() => props.onScrollToBottom('smooth')}
              />
            </MobileDockIsland>
          </div>
        </Show>
      </Layer>
    </Show>
  );
}
