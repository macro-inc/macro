import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { isEditableInput } from '@core/util/isEditableInput';
import {
  createScrollIntentTracker,
  type ScrollDirection,
} from '@core/util/scroll-intent';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import { useFloatRegionAnchor } from './FloatRegionScope';
import { FloatRegions, type ScrollDockSource } from './float-region-state';

const SCROLL_DOCK_THRESHOLD = 12;

type DockScrollSample = {
  top: number;
  user: boolean;
  direction?: ScrollDirection;
  programmatic?: boolean;
};
type DockScrollState = {
  hidden: boolean;
  previousTop: number;
  direction?: ScrollDirection;
  travel: number;
};
export type ScrollDockOptions = {
  active?: Accessor<boolean>;
  blocked?: Accessor<boolean>;
  /** A caller-owned imperative restore currently produces scroll events. */
  programmatic?: Accessor<boolean>;
};
type ScrollDockBehaviorOptions = {
  source: Accessor<ScrollDockSource | undefined>;
  dock: Accessor<HTMLElement | undefined>;
  enabled: Accessor<boolean>;
  drawerOpen: Accessor<boolean>;
  keyboardOpen: Accessor<boolean>;
};

/** Host-owned state; direction comes from scroll-intent, never from a second tracker. */
export function createScrollDockState() {
  const [state, setState] = createStore<DockScrollState>({
    hidden: false,
    previousTop: 0,
    travel: 0,
  });
  const rebase = (top: number) =>
    setState({ previousTop: top, direction: undefined, travel: 0 });
  const reveal = (top = state.previousTop) => {
    rebase(top);
    setState('hidden', false);
  };
  return {
    hidden: () => state.hidden,
    rebase,
    reveal,
    scroll: (sample: DockScrollSample) => {
      // Top visibility is an invariant, including a programmatic return to top.
      if (sample.top <= 1) {
        reveal(sample.top);
        return;
      }
      if (!sample.user || sample.programmatic || !sample.direction) {
        rebase(sample.top);
        return;
      }
      const delta = sample.top - state.previousTop;
      const sameDirection = state.direction === sample.direction;
      const distance = sample.direction === 'down' ? delta : -delta;
      const travel = Math.max(0, (sameDirection ? state.travel : 0) + distance);
      setState({
        previousTop: sample.top,
        direction: sample.direction,
        travel,
      });
      if (travel < SCROLL_DOCK_THRESHOLD) return;
      setState({ hidden: sample.direction === 'down', travel: 0 });
    },
  };
}

/** Bind the active view's intent to state owned by its FloatRegionHost. */
export function createScrollDockBehavior(options: ScrollDockBehaviorOptions) {
  const visibility = createScrollDockState();
  createEffect(
    on(
      [
        options.source,
        () => options.source()?.scroller(),
        options.enabled,
        options.drawerOpen,
        options.keyboardOpen,
        () => options.source()?.blocked() ?? false,
      ],
      ([source, element, enabled, drawerOpen, keyboardOpen, blocked]) => {
        visibility.reveal(element?.scrollTop ?? 0);
        if (
          !source ||
          !element ||
          !enabled ||
          drawerOpen ||
          keyboardOpen ||
          blocked
        )
          return;
        let intent = createScrollIntentTracker();
        const freshInput = () => {
          source.resume();
          intent = createScrollIntentTracker();
          visibility.rebase(element.scrollTop);
        };
        const resumeSuppressedInput = () => {
          if (source.suppressed() || source.programmatic()) freshInput();
        };
        const listen = <K extends keyof HTMLElementEventMap>(
          type: K,
          listener: (event: HTMLElementEventMap[K]) => void,
          settings?: AddEventListenerOptions
        ) => {
          element.addEventListener(type, listener, settings);
          onCleanup(() =>
            element.removeEventListener(type, listener, settings)
          );
        };
        listen(
          'pointerdown',
          (event) => {
            freshInput();
            intent.handlers.onPointerDown(event);
          },
          { passive: true }
        );
        listen('pointerup', (event) => intent.handlers.onPointerUp(event), {
          passive: true,
        });
        listen(
          'pointercancel',
          (event) => intent.handlers.onPointerCancel(event),
          { passive: true }
        );
        listen(
          'touchmove',
          (event) => {
            if (event.touches.length !== 1) {
              intent = createScrollIntentTracker();
              visibility.rebase(element.scrollTop);
              return;
            }
            intent.handlers.onTouchMove(event);
          },
          {
            passive: true,
          }
        );
        listen('touchend', (event) => intent.handlers.onTouchEnd(event), {
          passive: true,
        });
        listen('touchcancel', (event) => intent.handlers.onTouchCancel(event), {
          passive: true,
        });
        listen(
          'wheel',
          (event) => {
            if (event.ctrlKey) {
              intent = createScrollIntentTracker();
              visibility.rebase(element.scrollTop);
              return;
            }
            resumeSuppressedInput();
            intent.handlers.onWheel(event);
          },
          { passive: true }
        );
        listen('keydown', (event) => {
          const target = event.target;
          if (!(target instanceof Element)) return;
          // Bubbled caret keys belong to the nearest editor boundary, not the page.
          const editor = target.closest(
            '[contenteditable], [data-keyboard-input], [role="textbox"]'
          );
          const editing =
            isEditableInput(target) ||
            isEditableInput(editor) ||
            target instanceof HTMLSelectElement;
          const activating =
            (event.key === ' ' || event.key === 'Enter') &&
            target.closest('button, input, select, [role="button"]');
          // Arrow/Page keys on buttons still scroll natively. Editing and
          // activation keys instead cause caret or imperative focus movement.
          const followingLink =
            event.key === 'Enter' && target.closest('a[href]');
          if (
            event.defaultPrevented ||
            editing ||
            activating ||
            followingLink
          ) {
            intent = createScrollIntentTracker();
            visibility.rebase(element.scrollTop);
            return;
          }
          resumeSuppressedInput();
          intent.handlers.onKeyDown(event);
        });
        listen(
          'scroll',
          (event) => {
            if (event.target !== element) return;
            if (options.dock()?.contains(document.activeElement)) {
              visibility.reveal(element.scrollTop);
              intent = createScrollIntentTracker();
              return;
            }
            if (element.scrollTop <= 1) {
              visibility.reveal(element.scrollTop);
              intent = createScrollIntentTracker();
              return;
            }
            const programmatic = source.programmatic() || source.suppressed();
            const user = !programmatic && intent.isUserInteracting();
            visibility.scroll({
              top: element.scrollTop,
              user,
              direction: intent.lastDirection(),
              programmatic,
            });
            if (programmatic) intent = createScrollIntentTracker();
            else if (user) intent.observeScroll();
          },
          { passive: true }
        );
        onCleanup(() => visibility.reveal());
      }
    )
  );
  createEffect(
    on(options.dock, (dock) => {
      if (!dock) return;
      const reveal = () =>
        visibility.reveal(options.source()?.scroller()?.scrollTop ?? 0);
      dock.addEventListener('focusin', reveal);
      onCleanup(() => dock.removeEventListener('focusin', reveal));
    })
  );
  return visibility;
}

/** Opt one view into bottom-dock scroll intent. No visibility state lives in the view. */
export function useScrollDock(
  scroller: Accessor<HTMLElement | undefined>,
  options: ScrollDockOptions = {}
) {
  const panel = useSplitPanel();
  const scope = useFloatRegionAnchor();
  const [suppressed, setSuppressed] = createSignal(false);
  const source: ScrollDockSource = {
    scroller,
    isActive: () =>
      isTouchDevice() &&
      (panel?.isPanelActive() ?? true) &&
      (scope?.isActive() ?? true) &&
      (options.active?.() ?? true),
    blocked: () => options.blocked?.() ?? false,
    programmatic: () => options.programmatic?.() ?? false,
    suppressed,
    resume: () => setSuppressed(false),
  };
  onCleanup(FloatRegions.registerScrollDock(source));
  return { suppressProgrammaticScroll: () => setSuppressed(true) };
}
