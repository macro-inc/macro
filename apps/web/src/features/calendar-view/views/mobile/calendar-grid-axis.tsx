import { MOBILE_EDGE_FADE_FALLOFF, mobileEdgeFade } from '@core/util/edge-fade';
import {
  type Accessor,
  createEffect,
  createSignal,
  Index,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { createMobileGridAxis } from '../../primitives/create-mobile-grid-axis';

const AXIS_WIDTH = '--calendar-phone-axis-width';

/**
 * Widens the gutter, for everything inside `boundary` that lines up with it,
 * when its widest hour label and a gap on each side need more than the
 * stylesheet's width: a 12-hour clock in Korean (`오전 10시`) or Japanese.
 * Where the stylesheet sets no width (no phone layout), it leaves it unset.
 */
function fitGutterToLabels(boundary: HTMLElement, gutter: HTMLElement) {
  boundary.style.removeProperty(AXIS_WIDTH);
  if (getComputedStyle(boundary).getPropertyValue(AXIS_WIDTH).trim() === '')
    return;
  const labels = Array.from(
    gutter.querySelectorAll<HTMLElement>('[data-axis-label]')
  );
  const row = labels[0]?.parentElement;
  if (!row) return;
  const gap = Number.parseFloat(getComputedStyle(row).paddingRight) || 0;
  const widest = Math.max(
    ...labels.map((label) => label.getBoundingClientRect().width)
  );
  const needed = Math.ceil(widest + 2 * gap);
  if (needed > gutter.getBoundingClientRect().width)
    boundary.style.setProperty(AXIS_WIDTH, `${needed}px`);
}

/** One stationary gutter and time marker, outside every horizontally moving page. */
export function MobileCalendarGridAxis(props: {
  root: Accessor<HTMLElement | undefined>;
  viewport: Accessor<HTMLElement | undefined>;
  paused: Accessor<boolean>;
}) {
  const axis = createMobileGridAxis(props.root, props.viewport, props.paused);
  const labelBleed = () => Math.ceil((axis.state.labels[0]?.height ?? 14) / 2);
  let gutter: HTMLDivElement | undefined;
  // A web font that loads after the labels were measured changes their width.
  const [fontsLoaded, setFontsLoaded] = createSignal(0);
  if ('fonts' in document) {
    const loaded = () => setFontsLoaded((count) => count + 1);
    document.fonts.addEventListener('loadingdone', loaded);
    onCleanup(() => document.fonts.removeEventListener('loadingdone', loaded));
  }
  createEffect(
    on([props.viewport, () => axis.state.labels, fontsLoaded], ([boundary]) => {
      if (!boundary || !gutter) return;
      fitGutterToLabels(boundary, gutter);
      onCleanup(() => boundary.style.removeProperty(AXIS_WIDTH));
    })
  );
  return (
    <>
      <div
        ref={gutter}
        data-calendar-hour-axis
        class="pointer-events-none absolute left-0 z-10 overflow-hidden bg-panel text-xxs font-medium text-ink-extra-muted"
        style={{
          top: '0',
          height: `${axis.state.top + axis.state.height}px`,
          width: 'var(--calendar-phone-axis-width)',
        }}
      >
        <div
          class="absolute inset-x-0 overflow-hidden"
          style={{
            top: `${axis.state.top - labelBleed()}px`,
            height: `${axis.state.height + labelBleed()}px`,
          }}
        >
          <div
            style={{
              transform: `translateY(${labelBleed() - axis.state.scrollTop}px)`,
            }}
          >
            <Index each={axis.state.labels}>
              {(label) => (
                <div
                  class="absolute inset-x-0 whitespace-nowrap text-right"
                  classList={{ invisible: axis.coveredByNow(label()) }}
                  style={{
                    top: `${label().top}px`,
                    height: `${label().height}px`,
                    'padding-right': 'var(--calendar-phone-axis-gap)',
                  }}
                >
                  <span data-axis-label>{label().text}</span>
                </div>
              )}
            </Index>
            <Show when={axis.state.now}>
              {(now) => (
                <div
                  class="absolute inset-x-0 -translate-y-1/2 text-right font-semibold leading-normal text-accent"
                  style={{
                    top: `${now().top + now().height / 2}px`,
                    'padding-right': 'var(--calendar-phone-axis-gap)',
                  }}
                >
                  {now().text}
                </div>
              )}
            </Show>
          </div>
        </div>
      </div>
      <div
        class="pointer-events-none absolute inset-x-0 z-10 overflow-hidden"
        style={{ top: `${axis.state.top}px`, height: `${axis.state.height}px` }}
      >
        <div
          data-calendar-card-fade
          aria-hidden="true"
          class="absolute right-0 top-0"
          style={{
            left: 'var(--calendar-phone-axis-width)',
            height: `${MOBILE_EDGE_FADE_FALLOFF}px`,
            background: mobileEdgeFade('top', 'var(--color-surface-2)'),
            opacity: axis.faded() ? 1 : 0,
          }}
        />
      </div>
    </>
  );
}
