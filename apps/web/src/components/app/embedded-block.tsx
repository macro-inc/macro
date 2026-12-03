import {
  createPriorityCollapseController,
  PriorityCollapseOverflowSensor,
} from '@app/components/priority-collapse/PriorityCollapseOverflowSensor';
import {
  type SplitFileMenuActionGroups,
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import type {
  SplitHandle,
  SplitId,
} from '@components/app/split-layout/layoutManager';
import { createOwnedSlots } from '@components/app/split-layout/utils/createOwnedSlots';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { createBlockInstance } from '@core/orchestrator';
import {
  createEffect,
  createSignal,
  createUniqueId,
  on,
  Suspense,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';

export type EmbeddedBlockProps = {
  /** The editor to mount. */
  kind: 'md' | 'canvas';
  documentId: string;
  /** The document's name, until the block says otherwise. */
  name: string;
  /** Whether the person is working in it; focus moves in when it becomes so. */
  active: boolean;
  /** Close the embed, when the block asks to close its split. */
  onExit: () => void;
  /** A name for the hotkey scope, for whoever reads hotkey traces. */
  scopeName: string;
};

/**
 * A document's full editor mounted inside another surface (a canvas, Home),
 * in a panel of its own: a local split handle keeps the block from changing
 * the outer split's title, navigation history, toolbar or hotkeys. The host
 * owns when the embed takes input.
 */
export function EmbeddedBlock(props: EmbeddedBlockProps) {
  const kind = props.kind;
  const documentId = props.documentId;
  // Unmanaged block-in-block instances deliberately support repeated references.
  // Legacy `nested` means a read-only thumbnail. Mount the full editor here;
  // our isolated panel and the host's inert boundary own embed interaction.
  const instance = createBlockInstance(kind, documentId);
  const [attachHotkeys, scopeId] = useHotkeyDOMScope(props.scopeName);
  const [panelRef, setPanelRef] = createSignal<HTMLElement | null>(null);
  const [displayName, setDisplayName] = createSignal(props.name);
  const [contentOffsetTop, setContentOffsetTop] = createSignal(0);
  const [titleFileMenuRef, setTitleFileMenuRef] =
    createSignal<HTMLDivElement>();
  const [titleFileMenuTrigger, setTitleFileMenuTrigger] =
    createSignal<() => void>();
  const [titleFileMenuActions, setTitleFileMenuActions] =
    createSignal<SplitFileMenuActionGroups>();
  const slots = createOwnedSlots();
  const header = createPriorityCollapseController();
  const toolbar = createPriorityCollapseController();
  const layoutRefs: SplitPanelContextType['layoutRefs'] = {};
  // A local panel handle prevents an embedded block from changing the outer
  // split's title, navigation history, toolbar, or hotkey registrations.
  const handle: SplitHandle = {
    id: `${props.scopeName}-${createUniqueId()}` as SplitId,
    content: () => ({ type: kind, id: documentId }),
    close: props.onExit,
    canGoBack: () => false,
    canGoForward: () => false,
    goBack: () => {},
    goBackTo: () => false,
    goForward: () => {},
    reset: () => {},
    activate: () => {},
    isActive: () => props.active,
    isFirst: () => true,
    isLast: () => true,
    displayName,
    setDisplayName,
    toggleSpotlight: () => {},
    isSpotLight: () => false,
    isPopover: () => true,
    replace: () => {},
    adoptContentId: () => {},
    removeFromHistory: () => {},
    registerContentChangeListener: () => {},
    unregisterContentChangeListener: () => {},
    previousContent: () => null,
    history: () => [],
    meta: () => undefined,
    updateMeta: undefined,
    referredFrom: () => null,
    lastNavigationSource: () => null,
    lastNavigationCause: () => 'fresh',
    registerEntryStateCaptor: () => () => {},
    captureEntryState: () => {},
    currentEntryState: () => undefined,
    updateCurrentEntry: () => {},
  };
  const panel: SplitPanelContextType = {
    handle,
    splitHotkeyScope: scopeId,
    isInlinePreview: true,
    isPanelActive: () => props.active,
    panelRef,
    panelSize: { width: null, height: null },
    contentOffsetTop,
    setContentOffsetTop,
    bottomPanel: () => undefined,
    registerBottomPanel: () => () => {},
    layoutRefs,
    mobileHeaderOwner: createSignal<symbol>(),
    titleFileMenuRef,
    setTitleFileMenuRef,
    titleFileMenuTrigger,
    setTitleFileMenuTrigger,
    titleFileMenuActions,
    setTitleFileMenuActions,
    replaceOwnedSlot: slots.replace,
    headerCollapser: header.collapser,
    toolbarCollapser: toolbar.collapser,
  };
  createEffect(
    on(
      () => props.active,
      (active) => {
        if (active) panelRef()?.focus({ preventScroll: true });
      }
    )
  );
  return (
    <div
      tabIndex={-1}
      class="flex size-full min-h-0 flex-col"
      ref={(element) => {
        setPanelRef(element);
        attachHotkeys(element);
      }}
    >
      <div
        ref={header.setRow}
        class="flex h-10 shrink-0 items-center border-b border-edge-muted px-2"
      >
        <PriorityCollapseOverflowSensor
          controller={header}
          truncateAsLastResort
          class="min-w-0 flex-1"
          contentClass="flex items-center gap-1"
          contentRef={(element) => {
            layoutRefs.headerLeft = element;
          }}
        />
        <div
          ref={(element) => {
            layoutRefs.headerRight = element;
          }}
          class="flex items-center"
        />
      </div>
      <div ref={toolbar.setRow} class="flex shrink-0 items-center px-2">
        <PriorityCollapseOverflowSensor
          controller={toolbar}
          class="min-w-0 flex-1"
          contentClass="flex items-center gap-1"
          contentRef={(element) => {
            layoutRefs.toolbarLeft = element;
          }}
        />
        <div
          ref={(element) => {
            layoutRefs.toolbarRight = element;
          }}
        />
      </div>
      <div class="relative min-h-0 flex-1 overflow-hidden">
        <SplitPanelContext.Provider value={panel}>
          <Suspense
            fallback={
              <div class="p-4 text-base text-ink-muted">Loading editor…</div>
            }
          >
            <Dynamic component={instance.element} />
          </Suspense>
        </SplitPanelContext.Provider>
      </div>
    </div>
  );
}
