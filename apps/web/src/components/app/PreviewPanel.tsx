import { t } from '@app/lib/i18n';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import type { BlockOrchestrator } from '@core/orchestrator';
import { fireAndForget } from '@core/util/fireAndForget';
import { createContextProvider } from '@solid-primitives/context';
import { Skeleton } from '@ui/components/Skeleton';
import deepEqual from 'fast-deep-equal';
import {
  type Accessor,
  createMemo,
  createRenderEffect,
  createSignal,
  type JSX,
  on,
  Show,
  Suspense,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type {
  PreviewBlockTarget,
  PreviewPanelSelection,
} from './previewTarget';
import { SplitHeaderScope } from './SplitHeaderScope';
import type { SplitPanelContextType } from './split-layout/context';

export const [PreviewPanelContext, useMaybePreviewPanel] =
  createContextProvider(
    (props: {
      previewTarget: PreviewBlockTarget;
      previewEntity?: PreviewPanelSelection;
      onFocusOut?: VoidFunction;
      focusRequest?: number;
      onEscapeToList?: () => boolean;
      onReturnToList?: VoidFunction;
      onMarkDone?: PreviewMarkDone;
    }) => ({
      previewTarget: () => props.previewTarget,
      previewEntity: () => props.previewEntity,
      onFocusOut: () => props.onFocusOut?.(),
      /** See {@link PreviewPanelProps.focusRequest}. */
      focusRequest: () => props.focusRequest ?? 0,
      /** See {@link PreviewPanelProps.onEscapeToList}. */
      onEscapeToList: () => props.onEscapeToList?.() ?? false,
      returnToList: () => props.onReturnToList,
      /** See {@link PreviewPanelProps.onMarkDone}. */
      markDone: () => props.onMarkDone,
    })
  );

/**
 * Marks what the preview shows done as the host's own Mark done does, moving
 * on to the host's next item. False when the host shows nothing it can mark.
 */
export type PreviewMarkDone = () => boolean;

export type PreviewFrameProps = {
  splitPanelContext: SplitPanelContextType;
  onFocusOut?: VoidFunction;
  ref?: (el: HTMLElement) => void;
  headerLeading?: JSX.Element;
  /** The hosted view supplies its own header while retaining preview focus. */
  hideHeader?: boolean;
  /** A new value marks a new location, which hands focus back to the host. */
  locationKey?: Accessor<unknown>;
  /** While positive, focus may move into the preview. */
  focusRequest?: number;
  children: JSX.Element;
};

/**
 * Inline preview chrome: header and toolbar slots, focus containment, and a
 * split-panel context scoped to the preview. Content mounts as children.
 */
export function PreviewFrame(props: PreviewFrameProps) {
  const [interactedWith, setInteractedWith] = createSignal(false);
  const [attachHotkeys, previewHotkeyScope] =
    useHotkeyDOMScope('preview-panel');

  createRenderEffect(
    on(
      () => props.locationKey?.(),
      () => setInteractedWith(false)
    )
  );

  return (
    <div
      ref={(element) => {
        attachHotkeys(element);
        props.ref?.(element);
      }}
      class="flex size-full min-h-0 flex-col"
      onFocusIn={(event) => {
        if (interactedWith() || (props.focusRequest ?? 0) > 0) return;
        if (event.target.hasAttribute('data-allow-focus-in-preview')) {
          setInteractedWith(true);
          return;
        }
        const relatedTarget = event.relatedTarget;
        if (
          relatedTarget instanceof HTMLElement &&
          !event.currentTarget.contains(relatedTarget)
        ) {
          relatedTarget.focus();
        } else if (props.onFocusOut) {
          props.onFocusOut();
        } else {
          (event.target as HTMLElement).blur?.();
        }
      }}
      onPointerDown={() => setInteractedWith(true)}
      tabIndex={-1}
    >
      <SplitHeaderScope.Root
        panel={props.splitPanelContext}
        splitHotkeyScope={previewHotkeyScope}
        isInlinePreview
      >
        <Show when={!props.hideHeader}>
          <SplitHeaderScope.TopBar leading={props.headerLeading} />
        </Show>
        <SplitHeaderScope.Toolbar />
        <div class="min-h-0 flex-1">
          <Suspense
            fallback={
              <Skeleton.List label={t('common.loading')} class="px-2 pt-2" />
            }
          >
            {props.children}
          </Suspense>
        </div>
      </SplitHeaderScope.Root>
    </div>
  );
}

export type PreviewPanelProps = {
  target: PreviewBlockTarget | undefined;
  /** Re-open the same target without replacing its mounted block. */
  navigationRequest?: number;
  /** Live selection metadata when a row opened this route. */
  selectedEntity?: PreviewPanelSelection;
  /**
   * Positive when a click or Enter opened this target to work in: focus may
   * move into the preview, and a conversation's composer takes it, again
   * for each new value. Browsing the host's list leaves it at 0.
   */
  focusRequest?: number;
  /** Esc from the preview's content hands focus back to the host's list. */
  onEscapeToList?: () => boolean;
  orchestrator: BlockOrchestrator;
  splitPanelContext: SplitPanelContextType;
  onFocusOut?: VoidFunction;
  ref?: (el: HTMLElement) => void;
  headerLeading?: JSX.Element;
  /** Return directly to the owning list, independent of a detail's local history. */
  onReturnToList?: VoidFunction;
  /**
   * A done chosen inside the preview, such as an email's Mark done, is the
   * host's own Mark done of what it shows.
   */
  onMarkDone?: PreviewMarkDone;
};

function sameLocation(left: PreviewBlockTarget, right: PreviewBlockTarget) {
  return (
    left.blockType === right.blockType &&
    left.blockId === right.blockId &&
    deepEqual(left.params, right.params)
  );
}

function PreviewBlock(
  props: PreviewPanelProps & { target: PreviewBlockTarget }
) {
  const blockInstance = createMemo<
    ReturnType<BlockOrchestrator['createBlockInstance']> | undefined
  >((previous) => {
    const { blockType, blockId, aliasContext, params } = props.target;

    if (previous?.type === blockType && previous.id === blockId) {
      return previous;
    }

    return props.orchestrator.createBlockInstance(blockType, blockId, {
      aliasContext,
      params,
    });
  });

  // Fresh objects for the same block and params are not a navigation. Only a
  // new block or a new location should drive the block or reset focus.
  const location = createMemo(() => props.target, undefined, {
    equals: sameLocation,
  });
  const navigation = createMemo(
    () => ({ target: location(), request: props.navigationRequest ?? 0 }),
    undefined,
    {
      equals: (a, b) =>
        a.request === b.request && sameLocation(a.target, b.target),
    }
  );
  const locate = async (target: PreviewBlockTarget) => {
    const handle = await props.orchestrator.getBlockHandle(
      target.blockId,
      target.blockType
    );
    if (target.params) await handle?.goToLocationFromParams(target.params);
    else if (target.blockType === 'channel') await handle?.goToLatest();
  };

  createRenderEffect(
    on(navigation, ({ target }) => {
      if (!blockInstance()) return;
      fireAndForget(locate(target), 'preview-panel');
    })
  );

  return (
    <PreviewFrame
      splitPanelContext={props.splitPanelContext}
      onFocusOut={props.onFocusOut}
      ref={props.ref}
      headerLeading={props.headerLeading}
      locationKey={navigation}
      focusRequest={props.focusRequest}
    >
      <PreviewPanelContext
        previewTarget={props.target}
        previewEntity={props.selectedEntity}
        onFocusOut={props.onFocusOut}
        focusRequest={props.focusRequest}
        onEscapeToList={props.onEscapeToList}
        onReturnToList={props.onReturnToList}
        onMarkDone={props.onMarkDone}
      >
        <Show when={blockInstance()}>
          {(instance) => <Dynamic component={instance().element} />}
        </Show>
      </PreviewPanelContext>
    </PreviewFrame>
  );
}

/**
 * Renders an admitted block target inline. Hosts use createPreviewSelectionGuard
 * before changing the target so conflicts never replace their current detail view.
 */
export function PreviewPanel(props: PreviewPanelProps) {
  return (
    <div class="flex size-full min-h-0">
      <Show when={props.target}>
        {(target) => <PreviewBlock {...props} target={target()} />}
      </Show>
    </div>
  );
}
