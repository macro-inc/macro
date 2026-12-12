import type { NavigationStackChangeReason } from '@app/components/navigation-stack/NavigationStack';
import { goToChannelMessage } from '@block-channel/utils/link';
import { toast } from '@core/component/Toast/Toast';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { createSignal, onCleanup, untrack, useContext } from 'solid-js';
import {
  type PreviewBlockTarget,
  type PreviewPanelSelection,
  previewBlockTarget,
} from './previewTarget';
import type {
  ContentIdentity,
  ContentInstance,
} from './split-layout/contentInstanceRegistry';
import { SplitLayoutContext } from './split-layout/context';
import { useSplitPanelOrThrow } from './split-layout/layoutUtils';

/** A live row, or the block target a route already resolved it to. */
export type PreviewSelectionInput = PreviewPanelSelection | PreviewBlockTarget;

export type PreviewYieldOptions = {
  /**
   * Also hand keyboard focus to the pane that already shows the selection,
   * for an explicit open (a click or Enter). A preview following the
   * keyboard leaves focus in its list, or the next key would land in that
   * pane's editor.
   */
  focus?: boolean;
  /**
   * Leave this pane active instead of bringing forward the pane that already
   * shows the selection: the list stays the active split, so its keys keep
   * working while focus stays in it.
   */
  keepActive?: boolean;
};

type SelectPreview = (
  selection: PreviewSelectionInput | undefined,
  reason?: NavigationStackChangeReason,
  options?: PreviewYieldOptions
) => boolean;

export type PreviewSelectionGuard = SelectPreview & {
  /** Checks a requested selection without claiming it before navigation commits. */
  canSelect: SelectPreview;
  /**
   * Brings forward a pane the guard can't see that already shows the
   * requested selection, as a yielded selection does.
   */
  bringForward: (show: () => void, options?: PreviewYieldOptions) => void;
  /**
   * Whether a pane other than this one already shows the selection, without
   * yielding to it: no toast and no activation.
   */
  shownElsewhere: (selection: PreviewSelectionInput) => boolean;
  /**
   * Sends the place a selection opens at, such as a comment, to the view
   * that already shows its item. False when the selection names no place.
   */
  locateElsewhere: (selection: PreviewSelectionInput | undefined) => boolean;
};

/**
 * The place inside its item a target opens at, such as a comment, when it
 * names one. A project's params always name a section; only a discussion
 * message is a place to land on.
 */
function targetLocation(target: PreviewBlockTarget) {
  const params = target.params;
  if (!params) return;
  if (target.blockType !== 'initiative') return params;
  return 'discussionId' in params && params.discussionId ? params : undefined;
}

type TargetIdentity = { type: PreviewBlockTarget['blockType']; id: string };

/** Call after changing selection. Use canSelect before cancellable navigation. */
export function createPreviewSelectionGuard(): PreviewSelectionGuard {
  const layout = useContext(SplitLayoutContext);
  if (!layout) throw new Error('Preview selection requires a split layout');
  const manager = layout.manager;
  const panel = useSplitPanelOrThrow();
  const splitId = panel.handle.id;
  const owner = Symbol('inline-preview');
  // The split this view sits in is not another view showing the item: its
  // content can still name it while the router turns that address into this
  // view. Another view in this split still blocks.
  const isThisSplit = (view: ContentInstance) =>
    splitId !== undefined && view.owner === splitId;
  const heldElsewhere = (next: TargetIdentity) => {
    const existing = manager.findOpenView(next, { skip: isThisSplit });
    return existing && existing.owner !== owner ? existing : undefined;
  };
  const [current, setCurrent] = createSignal<ContentIdentity>();
  const activate = () => panel.handle.activate();
  const unregister = manager.registerOpenViews(() => {
    const content = current();
    return content
      ? [{ owner, content, activate, split: panel.handle.id }]
      : [];
  });
  onCleanup(unregister);

  const targetFor = (selection: PreviewSelectionInput | undefined) => {
    if (!selection) return;
    return 'blockType' in selection ? selection : previewBlockTarget(selection);
  };
  const identity = (target: PreviewBlockTarget | undefined) => {
    if (!target) return;
    return { type: target.blockType, id: target.blockId };
  };
  // A press on a row puts focus in this pane, and the split focus tracker
  // would hand activation back to it, so an explicit open moves focus to the
  // pane that shows the item, as opening it from Cmd+K does.
  const bringForward = (
    show: () => void,
    options: PreviewYieldOptions = {}
  ) => {
    if (options.keepActive) return;
    show();
    if (options.focus && !isTouchDevice()) manager.returnFocus();
  };
  const locateElsewhere = (selection: PreviewSelectionInput | undefined) => {
    const target = targetFor(selection);
    if (!target) return false;
    const params = target.params;
    if (target.blockType === 'channel') {
      const messageId =
        params && 'channel_message_id' in params
          ? params.channel_message_id
          : undefined;
      const threadId =
        params && 'channel_thread_id' in params
          ? params.channel_thread_id
          : undefined;
      if (typeof messageId !== 'string') return false;
      // Keep the current preview and send the location to its existing owner.
      fireAndForget(
        Telemetry.span('channel.navigate_from_preview', async (span) => {
          span.setAttr('channel.id', target.blockId);
          span.setAttr('message.id', messageId);
          try {
            await goToChannelMessage(
              manager.getOrchestrator(),
              target.blockId,
              messageId,
              typeof threadId === 'string' ? threadId : undefined
            );
          } catch (error) {
            span.error(error);
            throw error;
          }
        }),
        'preview-selection'
      );
      return true;
    }
    const location = targetLocation(target);
    const orchestrator = manager.getOrchestrator();
    // A view without a location handler, such as a project's preview, still
    // only comes forward and says so.
    if (
      !location ||
      !orchestrator.hasBlockHandle(target.blockId, target.blockType)
    )
      return false;
    fireAndForget(
      Telemetry.span('preview.locate_in_open_view', async (span) => {
        span.setAttr('block.type', target.blockType);
        span.setAttr('block.id', target.blockId);
        try {
          const handle = await orchestrator.getBlockHandle(
            target.blockId,
            target.blockType
          );
          span.setAttr('handle.found', handle !== undefined);
          await handle?.goToLocationFromParams(location);
        } catch (error) {
          span.error(error);
          throw error;
        }
      }),
      'preview-selection'
    );
    return true;
  };
  const canSelect: SelectPreview = (selection, reason = 'navigate', options) =>
    untrack(() => {
      const target = targetFor(selection);
      const next = identity(target);
      const existing = next && heldElsewhere(next);
      if (existing) {
        if (reason === 'navigate') {
          if (existing.activate) bringForward(existing.activate, options);
          if (!locateElsewhere(target)) toast.alert('Content already open');
        }
        return false;
      }
      return true;
    });
  // A host's route effect makes the first call as its view mounts. That
  // selection was already in the URL (a restored tab or layout), so a conflict
  // yields quietly: moving focus would bounce the user out of the tab they just
  // opened.
  let viewMounting = true;
  const select: SelectPreview = (
    selection,
    reason = viewMounting ? 'restore' : 'navigate',
    options
  ) => {
    viewMounting = false;
    if (!canSelect(selection, reason, options)) return false;
    setCurrent(identity(targetFor(selection)));
    return true;
  };

  const shownElsewhere = (selection: PreviewSelectionInput) => {
    const next = identity(targetFor(selection));
    return !!next && heldElsewhere(next) !== undefined;
  };

  return Object.assign(select, {
    canSelect,
    bringForward,
    shownElsewhere,
    locateElsewhere,
  });
}
