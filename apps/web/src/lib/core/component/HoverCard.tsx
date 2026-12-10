import { createHoverCardKeyboard } from '@core/component/hover-card-keyboard';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import {
  type HoverCardRootProps,
  HoverCard as KobalteHoverCard,
} from '@kobalte/core/hover-card';
import { cn } from '@ui/utils/classname';
import type { Accessor, JSX, Setter } from 'solid-js';
import {
  createContext,
  createEffect,
  createSignal,
  onCleanup,
  Show,
  useContext,
} from 'solid-js';

const stopPropagation = (event: Event) => event.stopPropagation();

type NestedHoverCardContext = {
  count: () => number;
  setCount: Setter<number>;
  entry: HoverCardEntry;
};

const HoverCardPortalNestedPreviewOpenContext = createContext<
  NestedHoverCardContext | undefined
>(undefined);

/**
 * Keeps the nearest parent hover card mounted while a portaled child surface
 * is active. Use this for menus and editors whose content leaves the hover
 * card's DOM subtree when it opens.
 */
export function useHoldParentHoverCardOpen(active: Accessor<boolean>) {
  const parentContext = useContext(HoverCardPortalNestedPreviewOpenContext);

  createEffect(() => {
    if (!parentContext || !active()) return;
    parentContext.setCount((count) => count + 1);
    onCleanup(() => parentContext.setCount((count) => count - 1));
  });
}

/**
 * Returns a closer for the nearest parent hover card, for content that hands
 * off to a surface drawn below the card, such as a dialog; a no-op outside one.
 */
export function useCloseParentHoverCard(): () => void {
  const parentContext = useContext(HoverCardPortalNestedPreviewOpenContext);
  return () => parentContext?.entry.close();
}

/** Returns whether the calling component is rendered inside a hover card. */
export function useIsInsideHoverCard() {
  return useContext(HoverCardPortalNestedPreviewOpenContext) !== undefined;
}

type HoverCardEntry = {
  parent?: HoverCardEntry;
  close: () => void;
  registeredGroup?: string;
  trigger?: HTMLElement;
  content?: HTMLElement;
};

type OpenDialogEntry = {
  getContent: () => HTMLElement | undefined;
  getAdditionalContent?: () => HTMLElement | undefined;
};

type PointerPosition = {
  screenX: number;
  screenY: number;
  clientX: number;
  clientY: number;
};

const DEFAULT_CHOKE_GROUP = 'hover-card';

// Kobalte hover-card instances do not coordinate with each other. Keep one
// open branch per group: a card opened from another card's *content* preserves
// its ancestors, while every unrelated card (including one whose trigger is
// merely inside another trigger) is closed.
const openHoverCardsByGroup = new Map<string, Set<HoverCardEntry>>();

// All currently open hover cards across every group (including chokeGroup=false),
// so opening a modal dialog can dismiss every card behind it at once.
const openHoverCards = new Set<HoverCardEntry>();
const openDialogs: OpenDialogEntry[] = [];
let listeningForDialogFocus = false;

// Track pointer position across dialog lifecycles so removing a modal backdrop
// under a stationary cursor cannot reopen a card via synthetic pointerenter.
let lastPointerPosition: PointerPosition | undefined;
let trackingDialogPointer = false;
let awaitingPointerMovementAfterDialog = false;
let guardPointerPosition: PointerPosition | undefined;

function recordPointerPosition(event: PointerEvent) {
  lastPointerPosition = {
    screenX: event.screenX,
    screenY: event.screenY,
    clientX: event.clientX,
    clientY: event.clientY,
  };
}

function onTriggerPointerEnter(event: PointerEvent) {
  if (
    awaitingPointerMovementAfterDialog &&
    guardPointerPosition &&
    pointerMovedFrom(event, guardPointerPosition)
  ) {
    disarmPointerMovementGuard();
  }
  recordPointerPosition(event);
}

function pointerMovedFrom(
  event: PointerEvent,
  origin: PointerPosition
): boolean {
  return (
    event.screenX !== origin.screenX ||
    event.screenY !== origin.screenY ||
    event.clientX !== origin.clientX ||
    event.clientY !== origin.clientY
  );
}

function disarmPointerMovementGuard() {
  if (!awaitingPointerMovementAfterDialog) return;
  awaitingPointerMovementAfterDialog = false;
  guardPointerPosition = undefined;
  window.removeEventListener('pointermove', onPointerMoveAfterDialog, true);
  window.removeEventListener('pointerdown', disarmPointerMovementGuard, true);
  window.removeEventListener('keydown', onKeyDownAfterDialog, true);
}

function onPointerMoveAfterDialog(event: PointerEvent) {
  recordPointerPosition(event);
  if (!guardPointerPosition) {
    guardPointerPosition = lastPointerPosition;
    return;
  }
  if (pointerMovedFrom(event, guardPointerPosition)) {
    disarmPointerMovementGuard();
  }
}

function onKeyDownAfterDialog(event: KeyboardEvent) {
  if (event.key === 'Escape' || event.repeat) return;
  if (
    event.target instanceof Element &&
    event.target.closest('[role="dialog"], [role="alertdialog"]')
  ) {
    return;
  }
  disarmPointerMovementGuard();
}

function armPointerMovementGuard() {
  guardPointerPosition = lastPointerPosition;
  if (awaitingPointerMovementAfterDialog) return;
  awaitingPointerMovementAfterDialog = true;
  window.addEventListener('pointermove', onPointerMoveAfterDialog, {
    capture: true,
    passive: true,
  });
  window.addEventListener('pointerdown', disarmPointerMovementGuard, {
    capture: true,
    passive: true,
  });
  window.addEventListener('keydown', onKeyDownAfterDialog, {
    capture: true,
    passive: true,
  });
}

function syncDialogPointerTracker() {
  if (openDialogs.length > 0 && !trackingDialogPointer) {
    window.addEventListener('pointermove', recordPointerPosition, {
      capture: true,
      passive: true,
    });
    trackingDialogPointer = true;
  } else if (openDialogs.length === 0 && trackingDialogPointer) {
    window.removeEventListener('pointermove', recordPointerPosition, true);
    trackingDialogPointer = false;
  }
}

function getRootTrigger(entry: HoverCardEntry): HTMLElement | undefined {
  let current = entry;
  while (current.parent) {
    current = current.parent;
  }
  return current.trigger;
}

function isTriggerInsideDialog(
  trigger: HTMLElement,
  dialog: OpenDialogEntry
): boolean {
  const content = dialog.getContent();
  if (content?.contains(trigger)) return true;

  const additional = dialog.getAdditionalContent?.();
  if (additional?.contains(trigger)) return true;

  return false;
}

function isBlockedByOpenDialog(entry: HoverCardEntry): boolean {
  const rootTrigger = getRootTrigger(entry);
  if (!rootTrigger) return false;

  const topDialog = openDialogs.at(-1);
  if (topDialog) {
    const content = topDialog.getContent();
    if (
      content?.isConnected &&
      !isTriggerInsideDialog(rootTrigger, topDialog)
    ) {
      return true;
    }
  }

  // Also guard triggers hidden behind raw modal dialogs (e.g. Launcher) that
  // do not go through `@ui` Dialog.
  if (rootTrigger.closest('[aria-hidden="true"]')) {
    const activeDialog = document.activeElement?.closest<HTMLElement>(
      '[role="dialog"], [role="alertdialog"]'
    );
    if (activeDialog && !activeDialog.contains(rootTrigger)) {
      return true;
    }
  }

  return false;
}

function onDocumentFocusIn(event: FocusEvent) {
  const target = event.target;
  if (!(target instanceof Element)) return;

  const dialog = target.closest<HTMLElement>(
    '[role="dialog"], [role="alertdialog"]'
  );
  if (!dialog) return;

  let dismissed = false;
  for (const openEntry of [...openHoverCards]) {
    if (openEntry.content?.contains(target)) continue;

    const rootTrigger = getRootTrigger(openEntry);
    if (rootTrigger && dialog.contains(rootTrigger)) continue;

    // Non-modal popovers and tours also use role="dialog" without hiding the
    // page behind them; only modal dialogs dismiss unrelated hover cards.
    const hidesTrigger =
      dialog.getAttribute('aria-modal') === 'true' ||
      Boolean(rootTrigger?.closest('[aria-hidden="true"]'));
    if (hidesTrigger) {
      openEntry.close();
      dismissed = true;
    }
  }
  if (dismissed) {
    armPointerMovementGuard();
  }
}

function syncDialogFocusListener() {
  if (openHoverCards.size > 0 && !listeningForDialogFocus) {
    document.addEventListener('focusin', onDocumentFocusIn, true);
    listeningForDialogFocus = true;
  } else if (openHoverCards.size === 0 && listeningForDialogFocus) {
    document.removeEventListener('focusin', onDocumentFocusIn, true);
    listeningForDialogFocus = false;
  }
}

function dismissOpenHoverCards() {
  for (const openEntry of [...openHoverCards]) {
    openEntry.close();
  }
}

/**
 * Registers an open modal dialog so hover cards opened before it close
 * immediately and triggers behind it cannot open while it is up. Triggers
 * inside the dialog still open above it.
 */
export function registerOpenDialog(dialog: OpenDialogEntry): () => void {
  disarmPointerMovementGuard();
  dismissOpenHoverCards();
  openDialogs.push(dialog);
  syncDialogPointerTracker();
  return () => {
    const index = openDialogs.lastIndexOf(dialog);
    if (index >= 0) openDialogs.splice(index, 1);
    syncDialogPointerTracker();
    if (openDialogs.length === 0) {
      armPointerMovementGuard();
    }
  };
}

function isAncestor(candidate: HoverCardEntry, entry: HoverCardEntry) {
  let parent = entry.parent;
  while (parent) {
    if (parent === candidate) return true;
    parent = parent.parent;
  }
  return false;
}

export type HoverCardComponentProps = {
  /** The trigger content to hover over */
  trigger: JSX.Element;
  /** The content to show in the hover card */
  content: JSX.Element;
  /** Additional class for content */
  anchorRef?: HTMLElement;
  /** Open delay in ms (default: 100) */
  openDelay?: number;
  /** Close delay in ms (default: 150) */
  closeDelay?: number;
  /** Gutter spacing (default: 8) */
  gutter?: number;
  /** Additional class for content */
  contentClass?: string;
  /** Receives the underlying Kobalte content element. */
  contentRef?: (element: HTMLElement) => void;
  /** Semantic z-index class for the portaled content. Defaults to `z-tool-tip`. */
  contentZIndexClass?: string;
  /**
   * Element type Kobalte should render the trigger as. Defaults to `span`.
   * Use `div` for block-level children or `nav` for navigation triggers.
   */
  triggerAs?: 'span' | 'div' | 'nav' | 'button';
  /** Accessible label applied to the trigger element. */
  triggerAriaLabel?: string;
  /** Click action for a button trigger that also opens a hover preview. */
  triggerOnClick?: JSX.EventHandler<HTMLElement, MouseEvent>;
  /** Keyboard action for a standalone interactive trigger. */
  triggerOnKeyDown?: JSX.EventHandler<HTMLElement, KeyboardEvent>;
  /** Class applied to the underlying trigger element. */
  triggerClass?: string;
  /** Receives the underlying Kobalte trigger element. */
  triggerRef?: (element: HTMLElement) => void;
  /** Tab index for the trigger element. Use -1 to remove from tab order. */
  triggerTabIndex?: number;
  /** Whether to disable the hover card */
  disabled?: boolean;
  /**
   * Cards in the same choke group share one open branch. Opening an unrelated
   * card closes the current branch; opening a card rendered inside another
   * card's content preserves its ancestors. Defaults to the app-wide rich
   * hover-card group. Pass false to opt out of coordination.
   */
  chokeGroup?: string | false;
  /**
   * Don't open from the synthetic pointerenter fired when the trigger mounts
   * under a stationary cursor (e.g. a chip inserted via keyboard); require
   * real pointer movement first.
   */
  requirePointerMovement?: boolean;
  /**
   * Keep the card open when a pointer-down lands on its own trigger. Use
   * when clicking the trigger shows the card instead of navigating away;
   * otherwise the pointer-down dismisses it and the click reopens it.
   */
  keepOpenOnTriggerPress?: boolean;
  /** Dismiss on outside scrolling (default: true). Disable for stationary triggers. */
  closeOnScroll?: boolean;
  /**
   * Let the keyboard reach the card's controls from a trigger that opens it
   * on focus (`createHoverCardKeyboard`), for a card holding actions. Read
   * once, when the card mounts.
   */
  keyboard?: boolean;
  /**
   * Let pointer events reach whatever the card overlays. Use for a purely
   * informational card that covers interactive content: without it the card
   * holds itself open under the pointer and swallows clicks meant for the
   * surface below.
   */
  passThroughPointerEvents?: boolean;
  /**
   * Keep presses inside the card from reaching the trigger's ancestors. Solid
   * delivers portaled events through the component tree, so without this a
   * click anywhere on a card opened from a list row also activates that row.
   */
  isolateClicks?: boolean;
  /** Callback when open state changes */
  onOpenChange?: (open: boolean) => void;
  /**
   * Optional controlled open state. When provided, the consumer is
   * responsible for syncing it via `onOpenChange` (e.g. so inner content
   * can dismiss the card via a close callback).
   */
  open?: boolean;
  /** Element that should receive the portaled hover-card content. */
  portalMount?: HTMLElement;
  /** Placement of the hover card */
  placement?: HoverCardRootProps['placement'];
  /** Whether the card should flip when it would overflow. */
  flip?: HoverCardRootProps['flip'];
  /** Whether the card should be constrained to the viewport. */
  fitViewport?: HoverCardRootProps['fitViewport'];
  /** Minimum distance between the card and the viewport edge. */
  overflowPadding?: HoverCardRootProps['overflowPadding'];
};

/**
 * A hover card component that supports nested hover cards.
 * When nested hover cards are open, parent cards are force-mounted to prevent closing.
 */
export function HoverCard(props: HoverCardComponentProps) {
  const parentNestedContext = useContext(
    HoverCardPortalNestedPreviewOpenContext
  );

  const [nestedOpenCount, setNestedOpenCount] = createSignal(0);
  const [isHoverCardOpen, setIsHoverCardOpen] = createSignal(false);
  const [contentEl, setContentEl] = createSignal<HTMLElement>();
  const [triggerEl, setTriggerEl] = createSignal<HTMLElement>();
  const [keyboardScopeEl, setKeyboardScopeEl] = createSignal<HTMLElement>();

  const keyboard = props.keyboard
    ? createHoverCardKeyboard({
        trigger: triggerEl,
        scope: keyboardScopeEl,
        content: contentEl,
        open: isHoverCardOpen,
        close: () => handleOpenChange(false),
      })
    : undefined;

  let entry: HoverCardEntry;

  const unregister = () => {
    const group = entry.registeredGroup;
    if (group === undefined) return;

    const entries = openHoverCardsByGroup.get(group);
    entries?.delete(entry);
    if (entries?.size === 0) openHoverCardsByGroup.delete(group);
    entry.registeredGroup = undefined;
  };

  const closeSelf = () => {
    keyboard?.returnFocusOnClose();
    unregister();
    setIsHoverCardOpen(false);
    props.onOpenChange?.(false);
  };

  entry = {
    parent: parentNestedContext?.entry,
    close: closeSelf,
  };

  const register = (): boolean => {
    const group = props.chokeGroup ?? DEFAULT_CHOKE_GROUP;
    if (group === false) {
      unregister();
      return true;
    }

    if (entry.registeredGroup !== group) unregister();

    let entries = openHoverCardsByGroup.get(group);
    if (!entries) {
      entries = new Set();
      openHoverCardsByGroup.set(group, entries);
    }

    const competitors = [...entries].filter(
      (openEntry) => openEntry !== entry && !isAncestor(openEntry, entry)
    );

    // When triggers contain each other, the deepest trigger is the user's
    // actual target. Keep it even if a broader ancestor trigger's longer open
    // delay expires afterward.
    const deeperTriggerIsOpen = competitors.some(
      (openEntry) =>
        entry.trigger &&
        openEntry.trigger &&
        entry.trigger.contains(openEntry.trigger)
    );
    if (deeperTriggerIsOpen) return false;

    // Register before closing competitors so their `unregister` calls cannot
    // remove this group's set from the map during the handoff.
    entries.add(entry);
    entry.registeredGroup = group;

    for (const openEntry of competitors) {
      openEntry.close();
    }

    return true;
  };

  const isDisabled = () => props.disabled || isTouchDevice();

  // Keep the internal open signal in sync with controlled `open` so the
  // nested-card tracking and choke group still work when consumers control state.
  createEffect(() => {
    if (props.open !== undefined) {
      const open = props.open && !isDisabled();
      const accepted =
        open && !isBlockedByOpenDialog(entry) ? register() : false;
      if (!accepted) {
        keyboard?.returnFocusOnClose();
        unregister();
      }
      setIsHoverCardOpen(accepted);
      if (open && !accepted) props.onOpenChange?.(false);
    }
  });

  createEffect(() => {
    if (!isHoverCardOpen()) {
      entry.content = undefined;
      return;
    }

    openHoverCards.add(entry);
    syncDialogFocusListener();
    onCleanup(() => {
      openHoverCards.delete(entry);
      syncDialogFocusListener();
    });
  });

  // `disabled` is reactive (property cards use it while their editor popover
  // is open), so an already-open uncontrolled card must close immediately.
  createEffect(() => {
    if (isDisabled() && isHoverCardOpen()) closeSelf();
  });

  createEffect(() => {
    if (isHoverCardOpen()) {
      parentNestedContext?.setCount((c) => c + 1);
      onCleanup(() => {
        parentNestedContext?.setCount((c) => c - 1);
      });
    }
  });

  // Distinguish real hovers from the synthetic pointerenter browsers fire
  // when the trigger mounts under a stationary cursor: only coordinate
  // changes across pointermove events count as movement (synthetic moves
  // repeat the same position).
  let pointerMoved = false;
  if (props.requirePointerMovement) {
    let lastX: number | undefined;
    let lastY: number | undefined;
    const onPointerMove = (e: PointerEvent) => {
      if (lastX !== undefined && (e.screenX !== lastX || e.screenY !== lastY)) {
        pointerMoved = true;
        window.removeEventListener('pointermove', onPointerMove, true);
        return;
      }
      lastX = e.screenX;
      lastY = e.screenY;
    };
    window.addEventListener('pointermove', onPointerMove, {
      capture: true,
      passive: true,
    });
    onCleanup(() =>
      window.removeEventListener('pointermove', onPointerMove, true)
    );
  }

  const handleOpenChange = (open: boolean) => {
    if (
      open &&
      (isDisabled() ||
        (props.requirePointerMovement && !pointerMoved) ||
        awaitingPointerMovementAfterDialog ||
        isBlockedByOpenDialog(entry))
    ) {
      return;
    }

    if (!open && nestedOpenCount() > 0) {
      return;
    }

    // A controlled caller can defer opening until its content is available.
    if (props.open !== undefined) {
      props.onOpenChange?.(open);
      return;
    }
    if (open && !register()) {
      setIsHoverCardOpen(false);
      props.onOpenChange?.(false);
      return;
    }
    if (!open) {
      keyboard?.returnFocusOnClose();
      unregister();
    }

    setIsHoverCardOpen(open);
    props.onOpenChange?.(open);
  };

  onCleanup(unregister);

  const shouldForceMount = () => isHoverCardOpen() && nestedOpenCount() > 0;

  // Dismiss on scroll outside the card content. Kobalte only listens for
  // pointermove to detect leaving the trigger, so a static cursor during
  // rapid scrolling never fires the close — leaving cards stranded as new
  // triggers slide under the cursor.
  createEffect(() => {
    if (!isHoverCardOpen() || props.closeOnScroll === false) return;

    const onScroll = (e: Event) => {
      const target = e.target;
      if (target instanceof Node && contentEl()?.contains(target)) return;
      handleOpenChange(false);
    };

    window.addEventListener('scroll', onScroll, {
      capture: true,
      passive: true,
    });
    onCleanup(() => {
      window.removeEventListener('scroll', onScroll, true);
    });
  });

  // Kobalte positions the card inside a wrapper element of its own, so opting
  // the content out of hit testing is not enough: the wrapper is the same size
  // and still takes the pointer.
  createEffect(() => {
    if (!props.passThroughPointerEvents) return;
    const positioner = contentEl()?.closest<HTMLElement>(
      '[data-popper-positioner]'
    );
    if (!positioner) return;
    positioner.style.pointerEvents = 'none';
    onCleanup(() => positioner.style.removeProperty('pointer-events'));
  });

  // Kobalte forwards these to the content's DismissableLayer but leaves them
  // out of the hover-card content types.
  const dismissableLayerProps = {
    onPointerDownOutside: (e: Event) => {
      if (
        props.keepOpenOnTriggerPress &&
        e.target instanceof Node &&
        entry.trigger?.contains(e.target)
      ) {
        e.preventDefault();
      }
    },
  };

  // Called inside the root below, whose context the trigger reads.
  const trigger = () => (
    <KobalteHoverCard.Trigger
      ref={(element) => {
        entry.trigger = element;
        setTriggerEl(element);
        props.triggerRef?.(element);
      }}
      as={props.triggerAs ?? 'span'}
      aria-label={props.triggerAriaLabel}
      {...(props.triggerAs === 'button'
        ? { type: 'button', role: 'button' }
        : {})}
      onClick={props.triggerOnClick}
      on:keydown={props.triggerOnKeyDown}
      onPointerEnter={onTriggerPointerEnter}
      class={props.triggerClass}
      // Touch disables the preview, but standalone keyboard actions stay usable.
      disabled={props.disabled || (isTouchDevice() && !props.triggerOnKeyDown)}
      tabIndex={props.triggerTabIndex}
    >
      {props.trigger}
    </KobalteHoverCard.Trigger>
  );

  return (
    <KobalteHoverCard
      getAnchorRect={
        props.anchorRef &&
        ((_triggerAnchor) => {
          return props.anchorRef?.getBoundingClientRect();
        })
      }
      placement={props.placement ?? 'bottom-start'}
      flip={props.flip}
      fitViewport={props.fitViewport}
      overflowPadding={props.overflowPadding}
      openDelay={props.openDelay ?? 100}
      closeDelay={props.closeDelay ?? 150}
      gutter={props.gutter ?? 8}
      open={!isDisabled() && isHoverCardOpen()}
      onOpenChange={handleOpenChange}
      forceMount={shouldForceMount()}
    >
      {/* The card's hotkey scope goes on this wrapper, never on the focusable
          trigger, which would then stand for the pane it sits in. */}
      <Show when={keyboard} fallback={trigger()}>
        <span class="contents" ref={setKeyboardScopeEl}>
          {trigger()}
        </span>
      </Show>

      {/* Opening the card leaves the portal's placeholder text node here, and
          closing it removes the node. Outside a wrapper that change reaches the
          trigger's parent, which can detach and reinsert the trigger; a press
          that closes the card then loses its click. */}
      <span class="contents">
        <KobalteHoverCard.Portal mount={props.portalMount}>
          <KobalteHoverCard.Content
            ref={(el) => {
              entry.content = el;
              setContentEl(el);
              props.contentRef?.(el);
            }}
            {...dismissableLayerProps}
            class={cn(
              props.contentZIndexClass ?? 'z-tool-tip',
              // `!` because the dismissable layer writes `pointer-events: auto`
              // onto this element.
              props.passThroughPointerEvents && 'pointer-events-none!',
              props.contentClass
            )}
          >
            <HoverCardPortalNestedPreviewOpenContext.Provider
              value={{
                count: nestedOpenCount,
                setCount: setNestedOpenCount,
                entry,
              }}
            >
              <Show when={props.isolateClicks} fallback={props.content}>
                <div
                  class="contents"
                  onClick={stopPropagation}
                  onMouseDown={stopPropagation}
                  onPointerDown={stopPropagation}
                >
                  {props.content}
                </div>
              </Show>
            </HoverCardPortalNestedPreviewOpenContext.Provider>
          </KobalteHoverCard.Content>
        </KobalteHoverCard.Portal>
      </span>
    </KobalteHoverCard>
  );
}
