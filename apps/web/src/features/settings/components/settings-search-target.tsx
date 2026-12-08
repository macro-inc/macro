import {
  type SettingsTarget,
  setSettingsTarget,
  settingsTarget,
} from '@core/signal/settingsTab';
import { isEditableInput } from '@core/util/isEditableInput';
import { createEffect, type JSX, onCleanup, untrack } from 'solid-js';
import type { SettingsSearchResult } from '../core/settings-search';

const SCROLL_PADDING = 16;
const USER_NAV_KEYS = new Set([
  'ArrowUp',
  'ArrowDown',
  'PageUp',
  'PageDown',
  'Home',
  'End',
  'Tab',
]);

function isEditableTarget(target: EventTarget | null): boolean {
  return (
    target instanceof Element &&
    (Boolean(isEditableInput(target)) ||
      (target instanceof HTMLElement && target.isContentEditable))
  );
}

function desiredScrollTop(
  page: HTMLElement,
  target: HTMLElement,
  focusTarget: HTMLElement
): number {
  const pageRect = page.getBoundingClientRect();
  if (pageRect.height === 0) return page.scrollTop;
  const targetRect = target.getBoundingClientRect();
  // Prefer showing the target section from its heading; if the focused control
  // inside it would sit outside the viewport (e.g. a long list above an input),
  // scroll far enough to bring the focused control completely into view.
  let top = page.scrollTop + targetRect.top - pageRect.top - SCROLL_PADDING;

  if (focusTarget !== target) {
    const focusRect = focusTarget.getBoundingClientRect();
    const focusBottomAfter = focusRect.bottom - (top - page.scrollTop);
    if (focusBottomAfter > pageRect.bottom - SCROLL_PADDING) {
      top += focusBottomAfter - (pageRect.bottom - SCROLL_PADDING);
    }

    const focusTopAfter = focusRect.top - (top - page.scrollTop);
    if (focusTopAfter < pageRect.top + SCROLL_PADDING) {
      top = page.scrollTop + focusRect.top - pageRect.top - SCROLL_PADDING;
    }
  }

  const clampedTop = Math.max(0, top);
  const maxScroll = page.scrollHeight - page.clientHeight;
  return maxScroll > 0 ? Math.min(clampedTop, maxScroll) : clampedTop;
}

let mountedTargets = 0;

/** Waits for a routed/lazy settings page, then reveals its matching control. */
export function SettingsSearchTarget(props: {
  /** A settings search hit, or any control to point out by its target. */
  result?: Pick<SettingsSearchResult, 'target'>;
  children: JSX.Element;
}) {
  let root!: HTMLDivElement;
  let lastSearchResult: Pick<SettingsSearchResult, 'target'> | undefined;
  let hasRun = false;
  let currentRequest: SettingsTarget | undefined;
  let currentRevealed = false;

  mountedTargets += 1;
  onCleanup(() => {
    mountedTargets -= 1;
    const pending = currentRequest ?? untrack(settingsTarget);
    if (!pending || untrack(settingsTarget) !== pending) return;
    if (currentRevealed) {
      setSettingsTarget(undefined);
      return;
    }
    // Wait a microtask before clearing an unrevealed request so a synchronous
    // tab swap that unmounts this page and mounts the destination page keeps
    // the request alive, while an abandoned unmount clears it.
    queueMicrotask(() => {
      if (mountedTargets === 0 && untrack(settingsTarget) === pending) {
        setSettingsTarget(undefined);
      }
    });
  });

  createEffect(() => {
    const request = settingsTarget();
    const searchResult = props.result;
    const searchResultChanged = searchResult !== lastSearchResult;
    const initialRun = !hasRun;
    hasRun = true;

    // A search result picked after mount supersedes any active external request.
    if (!initialRun && searchResultChanged && searchResult && request) {
      currentRequest = undefined;
      currentRevealed = false;
      setSettingsTarget(undefined);
      return;
    }

    lastSearchResult = searchResult;
    currentRequest = request;
    currentRevealed = false;

    const result = request ?? (searchResultChanged ? searchResult : undefined);
    if (!result) return;
    let highlighted: HTMLElement | undefined;
    let focusedElement: HTMLElement | undefined;
    let userScrolled = false;
    let tracked:
      | {
          page: HTMLElement;
          content: Element | null;
          target: HTMLElement;
          focusTarget: HTMLElement;
        }
      | undefined;
    let resizeObserver: ResizeObserver | undefined;

    const clearRequest = () => {
      if (request && untrack(settingsTarget) === request) {
        setSettingsTarget(undefined);
      }
    };

    const takeoverHost =
      root.closest<HTMLElement>('[data-settings-panel]') ?? root;

    const detachTakeoverListeners = () => {
      takeoverHost.removeEventListener('wheel', onUserScroll);
      takeoverHost.removeEventListener('touchstart', onUserScroll);
      takeoverHost.removeEventListener('pointerdown', onUserScroll);
      takeoverHost.removeEventListener('keydown', onUserKeyDown);
    };

    const detachPageTracking = () => {
      resizeObserver?.disconnect();
      resizeObserver = undefined;
      tracked = undefined;
    };

    const stopTracking = () => {
      observer.disconnect();
      detachTakeoverListeners();
      detachPageTracking();
    };

    const onUserScroll = () => {
      userScrolled = true;
      stopTracking();
      clearRequest();
    };

    const onUserKeyDown = (event: KeyboardEvent) => {
      const isSpaceScroll =
        event.key === ' ' && !isEditableTarget(event.target);
      if (!USER_NAV_KEYS.has(event.key) && !isSpaceScroll) return;
      userScrolled = true;
      stopTracking();
      clearRequest();
    };

    const observePageLayout = (
      page: HTMLElement,
      target: HTMLElement,
      focusTarget: HTMLElement
    ) => {
      const content = page.firstElementChild;
      if (
        tracked &&
        tracked.page === page &&
        tracked.content === content &&
        tracked.target === target &&
        tracked.focusTarget === focusTarget
      ) {
        return;
      }
      detachPageTracking();
      tracked = { page, content, target, focusTarget };

      if (typeof ResizeObserver === 'undefined') return;
      resizeObserver = new ResizeObserver(() => {
        if (!userScrolled) reveal();
      });
      resizeObserver.observe(page);
      if (content) {
        resizeObserver.observe(content);
      }
      resizeObserver.observe(target);
      if (focusTarget !== target) {
        resizeObserver.observe(focusTarget);
      }
    };

    const reveal = () => {
      if (userScrolled) return true;
      const candidates = root.querySelectorAll<HTMLElement>(
        '[data-settings-target]'
      );
      const target = result.target
        ? [...candidates].find(
            (el) => el.dataset.settingsTarget === result.target
          )
        : root.querySelector<HTMLElement>('[data-settings-page] h1');
      if (!target) return false;
      const focusTarget = request?.focusSelector
        ? target.querySelector<HTMLElement>(request.focusSelector)
        : target;
      if (!focusTarget) return false;
      target.tabIndex = -1;
      const page = target.closest<HTMLElement>('[data-settings-page]');
      if (page) {
        const nextTop = desiredScrollTop(page, target, focusTarget);
        if (Math.abs(nextTop - page.scrollTop) > 0.5) {
          page.scrollTo({ top: nextTop, behavior: 'instant' });
        }
        // Keep the target aligned if Suspense fallbacks or async sections
        // above or inside it collapse/expand after initial reveal.
        observePageLayout(page, target, focusTarget);
      }
      const active = document.activeElement;
      const focusDropped = !active || active === document.body;
      if (!focusedElement || (!focusedElement.isConnected && focusDropped)) {
        focusTarget.focus({ preventScroll: true });
        focusedElement = focusTarget;
      }
      if (highlighted !== target) {
        highlighted?.classList.remove('ring-2', 'ring-accent', 'ring-offset-2');
        target.classList.add('ring-2', 'ring-accent', 'ring-offset-2');
        highlighted = target;
      }
      currentRevealed = true;
      return true;
    };

    const observer = new MutationObserver(() => {
      if (!userScrolled) reveal();
    });
    // Arm takeover listeners immediately on the settings panel (including its
    // sidebar) so scrolling, clicking, or navigating anywhere in settings while
    // an async section is still loading cancels the pending request instead of
    // letting reveal() steal scroll or focus once the section arrives.
    takeoverHost.addEventListener('wheel', onUserScroll, { passive: true });
    takeoverHost.addEventListener('touchstart', onUserScroll, {
      passive: true,
    });
    takeoverHost.addEventListener('pointerdown', onUserScroll, {
      passive: true,
    });
    takeoverHost.addEventListener('keydown', onUserKeyDown);
    reveal();
    // Stay attached through the reveal window so async Suspense/query
    // insertions or removals keep the target in view until the user scrolls.
    observer.observe(root, { childList: true, subtree: true });
    const timeout = setTimeout(() => {
      stopTracking();
      highlighted?.classList.remove('ring-2', 'ring-accent', 'ring-offset-2');
      clearRequest();
    }, 4000);
    onCleanup(() => {
      clearTimeout(timeout);
      stopTracking();
      highlighted?.classList.remove('ring-2', 'ring-accent', 'ring-offset-2');
    });
  });
  return (
    <div ref={root} class="relative h-full min-h-0">
      {props.children}
    </div>
  );
}
