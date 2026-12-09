import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { isPlatform } from '@core/util/platform';
import { autoUpdate } from '@floating-ui/dom';
import { createElementSize } from '@solid-primitives/resize-observer';
import { cn, Layer } from '@ui';
import {
  createEffect,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  FLOAT_REGIONS,
  type FloatRegionName,
  FloatRegions,
} from './float-region-state';
import { createScrollDockBehavior } from './scroll-dock';

/**
 * The mobile bottom-chrome host: an ordered stack of floating regions
 * (`accessory`, live `call`, then `dock`) anchored to the layout bottom.
 * Positioned `absolute` (not `fixed`) so the --dvh squish from
 * useAppSquishHandlers lifts the whole stack above the virtual keyboard.
 *
 * Publishes its height as `--mobile-content-inset-bottom` on <html> for content that
 * needs bottom clearance. Empty regions collapse (`empty:hidden`), so the
 * variable tracks reserved layout height, including a translated hidden dock.
 */
export function FloatRegionHost(props: {
  navigationEdge?: 'left' | 'right' | 'bottom';
}) {
  const [hostRef, setHostRef] = createSignal<HTMLDivElement>();
  const size = createElementSize(hostRef);
  const dockRef = () => FloatRegions.mount('dock');
  const dockSize = createElementSize(dockRef);
  const [spacing, setSpacing] = createStore({ gap: 0, bottom: 0 });
  const bottomDock = () =>
    props.navigationEdge !== 'left' && props.navigationEdge !== 'right';
  const dockVisibility = createScrollDockBehavior({
    source: FloatRegions.scrollDockSource,
    dock: dockRef,
    enabled: () => bottomDock() && (dockSize.height ?? 0) > 0,
    drawerOpen: FloatRegions.drawerOpen,
    keyboardOpen: virtualKeyboardVisible,
  });
  createEffect(
    on([hostRef, () => size.height, () => size.width], ([host]) => {
      if (!host) return;
      const style = getComputedStyle(host);
      setSpacing({
        gap: Number.parseFloat(style.rowGap) || 0,
        bottom: Number.parseFloat(style.paddingBottom) || 0,
      });
    })
  );
  const [accessoryBounds, setAccessoryBounds] = createSignal<{
    anchor: HTMLElement;
    left: number;
    width: number;
  }>();
  const measureAccessory = () => {
    const host = hostRef();
    const anchor = FloatRegions.anchor('accessory');
    if (!host || !anchor) return;
    const hostBounds = host.getBoundingClientRect();
    const paneBounds = anchor.getBoundingClientRect();
    const left = Math.max(hostBounds.left, paneBounds.left);
    const right = Math.min(hostBounds.right, paneBounds.right);
    setAccessoryBounds({
      anchor,
      left: left - hostBounds.left,
      width: Math.max(0, right - left),
    });
  };
  createEffect(
    on(
      [
        hostRef,
        () => FloatRegions.anchor('accessory'),
        () => props.navigationEdge,
      ],
      ([host, anchor]) => {
        if (!host || !anchor) return;
        // Pane swaps and sidebar animations can move a pane without resizing it.
        onCleanup(
          autoUpdate(anchor, host, measureAccessory, { animationFrame: true })
        );
      }
    )
  );
  const accessoryStyle = () => {
    const bounds = accessoryBounds();
    if (!bounds || bounds.anchor !== FloatRegions.anchor('accessory')) return;
    return { 'margin-left': `${bounds.left}px`, width: `${bounds.width}px` };
  };
  const regionStyle = (region: FloatRegionName): JSX.CSSProperties => {
    const style: JSX.CSSProperties =
      region === 'accessory' ? (accessoryStyle() ?? {}) : {};
    if (region === 'dock' && !bottomDock()) {
      Object.assign(style, {
        position: 'fixed',
        top: 'var(--native-navigation-top, calc(var(--safe-top, 0px) + var(--mobile-chrome-gutter)))',
        bottom:
          'var(--native-navigation-bottom, calc(var(--safe-bottom, 0px) + var(--mobile-chrome-gutter)))',
        left:
          props.navigationEdge === 'left'
            ? 'var(--native-navigation-left, calc(var(--safe-left, 0px) + var(--mobile-chrome-gutter)))'
            : undefined,
        right:
          props.navigationEdge === 'right'
            ? 'var(--native-navigation-right, calc(var(--safe-right, 0px) + var(--mobile-chrome-gutter)))'
            : undefined,
        width: 'var(--mobile-chrome-button-size)',
        'justify-content': 'flex-end',
      });
    }
    if (bottomDock() && dockVisibility.hidden()) {
      style.transform =
        region === 'dock'
          ? `translateY(calc(100% + ${spacing.bottom + spacing.gap}px))`
          : `translateY(${(dockSize.height ?? 0) + spacing.gap}px)`;
    }
    return style;
  };

  createEffect(() => {
    const height = size.height ?? 0;
    FloatRegions.setHostHeight(height);
    document.documentElement.style.setProperty(
      '--mobile-content-inset-bottom',
      `${height}px`
    );
  });
  onCleanup(() => {
    FloatRegions.setHostHeight(0);
    document.documentElement.style.removeProperty(
      '--mobile-content-inset-bottom'
    );
  });

  return (
    <Layer depth={3}>
      <div
        ref={setHostRef}
        style={{
          left: `calc(var(--safe-left, 0px) + ${props.navigationEdge === 'left' ? 'var(--native-navigation-content-inset, calc(var(--mobile-chrome-button-size) + 2 * var(--mobile-chrome-gutter)))' : '0px'})`,
          right: `calc(var(--safe-right, 0px) + ${props.navigationEdge === 'right' ? 'var(--native-navigation-content-inset, calc(var(--mobile-chrome-button-size) + 2 * var(--mobile-chrome-gutter)))' : '0px'})`,
        }}
        class={cn(
          // The stack's own spacing rides the px --mobile-chrome-* vars
          // (see index.css): chrome must not track the OS text-size setting.
          // Only the chrome pins itself — accessory contributions (compose /
          // reply bars) keep rem sizing.
          'pointer-events-none absolute inset-x-0 bottom-0 z-mobile-nav-bar flex flex-col gap-(--mobile-chrome-gutter) pb-(--mobile-chrome-gutter)',
          isNativeMobilePlatform() &&
            (props.navigationEdge === 'left' || props.navigationEdge === 'right'
              ? 'pb-[max(var(--mobile-chrome-gutter),var(--safe-bottom,0px))]'
              : 'pb-[max(28px,var(--safe-bottom,0px))]'),
          isPlatform('android') &&
            'pb-[calc(var(--safe-bottom,0px)+var(--mobile-chrome-gutter))]',
          virtualKeyboardVisible() && 'pb-(--mobile-chrome-gutter)'
        )}
      >
        <For each={FLOAT_REGIONS}>
          {(region) => (
            <div
              data-float-region={region}
              inert={region === 'dock' && dockVisibility.hidden()}
              aria-hidden={
                region === 'dock' && dockVisibility.hidden() ? true : undefined
              }
              ref={(el) => FloatRegions.setMount(region, el)}
              class={cn(
                'flex w-full flex-col empty:hidden transition-transform duration-180 ease-out motion-reduce:transition-none',
                // Solid's Portal adds a wrapper between this slot and the dock.
                region === 'dock' &&
                  props.navigationEdge !== 'bottom' &&
                  props.navigationEdge !== undefined &&
                  '[&>div]:h-full [&>div]:min-h-0'
              )}
              style={regionStyle(region)}
            />
          )}
        </For>
      </div>
    </Layer>
  );
}
