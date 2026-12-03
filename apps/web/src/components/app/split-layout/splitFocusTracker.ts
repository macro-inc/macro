import { activeElement, lastFocusChangeAt } from '@app/signal/focus';
import { splitContainerSelector } from '@core/dom-selectors';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { isEditableInput } from '@core/util/isEditableInput';
import { type Accessor, createEffect, on, onCleanup } from 'solid-js';
import {
  SplitEvent,
  type SplitEventWithType,
  type SplitId,
  type SplitManager,
  type SplitState,
} from './layoutManager';
import { shouldAutofocusNavigation } from './should-autofocus-navigation';

function getParentSplitId(element: Element | null) {
  if (!element || !element.isConnected) return null;
  const splitParent = element.closest(splitContainerSelector);
  if (!splitParent) return null;
  const splitId = splitParent.getAttribute('data-split-id');
  if (!splitId) return null;
  return splitId as SplitId;
}

/**
 * Manages focus / active between splits
 *
 * When a split is focused, it should become the active split.
 * When a split looses focus to a non-split element, the active split should NOT change.
 * Inserting / Removing splits are explicitly handled:
 *   - When a split is inserted, it should be focused and activated
 *   - When a split is removed, the next split should be focused
 */
export function createSplitFocusTracker(props: {
  splitManager: SplitManager;
  panelRefs: Map<SplitId, HTMLDivElement>;
  splits: Accessor<ReadonlyArray<SplitState>>;
}) {
  const DEBOUNCE = 40;
  // How long after an activation a focus change is taken as part of it.
  const ACTIVATION_SETTLE_MS = DEBOUNCE + 50;
  // How soon after a press focus falling to nothing still answers it.
  const PRESS_FOCUS_LOSS_MS = 1000;
  const activeSplitId = () => props.splitManager.activeSplitId();

  const currentSplitsIds = () => new Set(props.splits().map((s) => s.id));
  // Weak, so the element last focused in a split doesn't keep a view the
  // split has left alive.
  const lastFocusedChildBySplitId: Map<
    SplitId,
    WeakRef<HTMLElement>
  > = new Map();
  createEffect(
    on(currentSplitsIds, (ids) => {
      for (const key of lastFocusedChildBySplitId.keys()) {
        if (!ids.has(key)) {
          lastFocusedChildBySplitId.delete(key);
        }
      }
    })
  );

  const isElementInPanel = (
    panelId: SplitId,
    element: Element | null
  ): boolean => {
    const panelRef = props.panelRefs.get(panelId);
    if (!panelRef || element === null) return false;
    return panelRef === element || panelRef.contains(element);
  };

  const focusSplitById = (id: SplitId) => {
    const splitPanelRef = props.panelRefs.get(id);
    if (!splitPanelRef) {
      console.warn(`Tried to focus split with id ${id} but it doesn't exist`);
      return;
    }

    // return if panel has a child already with focus.
    if (
      splitPanelRef.contains(document.activeElement) &&
      splitPanelRef !== document.activeElement
    )
      return;

    // look for a child to return focus to.
    const child = lastFocusedChildBySplitId.get(id)?.deref();
    if (child && child.isConnected && splitPanelRef.contains(child)) {
      child.focus();
      return;
    }

    splitPanelRef.focus();
  };

  const activateFocusedSplit = (element: Element) => {
    const splitId = activeSplitId();
    if (!splitId) return;

    const doesActiveSplitHaveFocus = isElementInPanel(splitId, element);

    if (doesActiveSplitHaveFocus) {
      return;
    }

    let splitWithFocus: SplitId | undefined;
    // Only splits on screen may claim activation; on mobile that is the
    // front pane, not the one mounted behind it.
    for (const split of props.splitManager.getVisibleSplits()) {
      if (isElementInPanel(split.id, element)) {
        splitWithFocus = split.id;
        break;
      }
    }

    if (splitWithFocus) {
      props.splitManager.activateSplit(splitWithFocus);
    }
  };

  const visibleSplitContaining = (element: Element) =>
    props.splitManager
      .getVisibleSplits()
      .find((split) => isElementInPanel(split.id, element))?.id;

  // The split the latest press landed in, and the split focus last entered,
  // each recorded as it happens. A press on a row whose open replaces that
  // row (a Tasks or Mail list opening in place) focuses it only until the
  // open removes it, often before the tracker acts on that focus, and focus
  // falls to nothing; the press still says which split the person chose.
  let lastPress: { splitId: SplitId; at: number } | undefined;
  let lastFocusIn: { splitId: SplitId; at: number } | undefined;
  // When the person last pressed or typed anywhere.
  let lastInputAt = 0;
  const recordKey = () => {
    lastInputAt = performance.now();
  };
  const splitOfEvent = (event: Event) =>
    event.target instanceof Element
      ? visibleSplitContaining(event.target)
      : undefined;
  const recordPress = (event: PointerEvent) => {
    lastInputAt = performance.now();
    if (event.button !== 0 || event.isPrimary === false) return;
    const splitId = splitOfEvent(event);
    lastPress = splitId ? { splitId, at: performance.now() } : undefined;
  };
  const recordFocusIn = (event: FocusEvent) => {
    const splitId = splitOfEvent(event);
    lastFocusIn = splitId ? { splitId, at: performance.now() } : undefined;
  };
  document.addEventListener('pointerdown', recordPress, { capture: true });
  document.addEventListener('focusin', recordFocusIn, { capture: true });
  document.addEventListener('keydown', recordKey, { capture: true });
  onCleanup(() => {
    document.removeEventListener('keydown', recordKey, { capture: true });
    document.removeEventListener('pointerdown', recordPress, {
      capture: true,
    });
    document.removeEventListener('focusin', recordFocusIn, { capture: true });
  });

  const activatePressedSplit = () => {
    const press = lastPress;
    if (!press || press.splitId === activeSplitId()) return;
    // Only when the press moved focus into its split, so focus lost elsewhere
    // (a press that kept focus in another split, on a header button or a
    // scrollbar) never activates it. The press, its focus and the loss can
    // share one timestamp, so equal times count as in order.
    const focused = lastFocusIn;
    if (focused?.splitId !== press.splitId || focused.at < press.at) return;
    // An activation since the press answered it, such as the new split a
    // Shift-click opened or another split brought forward.
    if (press.at <= props.splitManager.lastActivatedAt()) return;
    const sincePress = lastFocusChangeAt() - press.at;
    if (sincePress < 0 || sincePress > PRESS_FOCUS_LOSS_MS) return;
    if (
      !props.splitManager
        .getVisibleSplits()
        .some((split) => split.id === press.splitId)
    )
      return;
    props.splitManager.activateSplit(press.splitId);
  };

  // Whether the person moved focus: a press or key came after the latest
  // activation. A list putting focus back on its row as it re-renders, or a
  // menu returning focus, doesn't choose a split. A click into an iframe
  // reaches only the iframe's document, and once the active split has closed
  // the next focus picks its successor.
  const personMovedFocus = (element: Element) =>
    lastInputAt > props.splitManager.lastActivatedAt() ||
    element instanceof HTMLIFrameElement ||
    !props.splits().some((split) => split.id === activeSplitId());

  const findNextSplitToActivate = (splitIndex: number): SplitId | undefined => {
    const nextSplitId =
      splitIndex === 0
        ? props.splits()[0].id
        : props.splits()[splitIndex - 1].id;

    return nextSplitId;
  };

  const focusFromEvent = (event: SplitEventWithType) => {
    // Navigation can finish after app chrome has focused its search input.
    // Preserve that editing session; explicit ReturnFocus still takes the pane.
    const active = document.activeElement;
    if (
      isEditableInput(active) &&
      !Array.from(props.panelRefs.values()).some((panel) =>
        panel.contains(active)
      )
    ) {
      if (
        event.type === SplitEvent.Remove &&
        !props.splits().some((split) => split.id === activeSplitId())
      ) {
        const next = findNextSplitToActivate(event.splitIndex);
        if (next) props.splitManager.activateSplit(next);
      }
      return;
    }
    switch (event.type) {
      case SplitEvent.Insert: {
        if (event.activate === false) break;
        focusSplitById(event.splitId);
        break;
      }
      case SplitEvent.ContentChange: {
        // The pane stays mounted when its content changes, so its one-time
        // autofocus does not run again. Focus the new content's shell if no
        // child has claimed focus by the time navigation finishes.
        if (isTouchDevice()) break;
        if (!shouldAutofocusNavigation(event.referredFrom, event.cause)) break;
        if (event.splitId !== activeSplitId()) break;
        const panel = props.panelRefs.get(event.splitId);
        if (!panel || panel.contains(document.activeElement)) break;
        panel.focus({ preventScroll: true });
        break;
      }
      case SplitEvent.Remove: {
        const splitId = findNextSplitToActivate(event.splitIndex);
        if (splitId) {
          focusSplitById(splitId);
        }
        break;
      }
    }
  };

  // Both of these effects need to be debounced to prevent race conditions.
  // The button for creating a new split itself is in a SplitPanel. This means that without the debounce,
  // the button in the old split might trigger another focus event and re-active the old split.
  let focusTimeout: ReturnType<typeof setTimeout> | undefined;
  let activateTimeout: ReturnType<typeof setTimeout> | undefined;

  // Disposal must cancel pending debounced work so it cannot focus stale
  // panels or activate splits on a torn-down manager after unmount.
  onCleanup(() => {
    clearTimeout(focusTimeout);
    clearTimeout(activateTimeout);
  });

  /** Listens for explicit events from layoutManager that might trigger focus changes */
  createEffect(
    on(
      () => props.splitManager.events(),
      (newEvent) => {
        if (!newEvent) return;
        if (focusTimeout) {
          clearTimeout(focusTimeout);
        }
        if (newEvent.type === SplitEvent.ReturnFocus) {
          const id = props.splitManager.activeSplitId();
          if (id) {
            focusSplitById(id);
          }
          return;
        }
        focusTimeout = setTimeout(() => {
          focusFromEvent(newEvent);
        }, DEBOUNCE);
      }
    )
  );

  /** Listens for focus changes on the document */
  createEffect(
    on(activeElement, (element) => {
      if (activateTimeout) {
        clearTimeout(activateTimeout);
      }
      if (!element || element === document.body) {
        activateTimeout = setTimeout(activatePressedSplit, DEBOUNCE);
        return;
      }

      const parentId = getParentSplitId(element);
      if (
        parentId &&
        element instanceof HTMLElement &&
        !element.closest('[data-no-focus-restore]')
      ) {
        lastFocusedChildBySplitId.set(parentId, new WeakRef(element));
      }

      activateTimeout = setTimeout(() => {
        // Only focus that moved well after the latest activation claims it.
        // Focus that moved before (the press that opened a new split) was
        // already answered by that activation, and focus a menu or dialog
        // hands back to its trigger just after it isn't the person moving.
        // Effects can run long after both while a split renders, so this
        // compares when they happened, not when they're seen.
        const sinceActivation =
          lastFocusChangeAt() - props.splitManager.lastActivatedAt();
        if (sinceActivation < ACTIVATION_SETTLE_MS) return;
        if (!personMovedFocus(element)) return;

        activateFocusedSplit(element);
      }, DEBOUNCE);
    })
  );

  return { focusSplitById };
}
