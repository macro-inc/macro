import { ChangesSplit } from '@app/features/changes/changes';
import { SidePanel, useSidePanel } from '@components/app/side-panel';
import { SplitPanelContext } from '@components/app/split-layout/context';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createElementSize } from '@solid-primitives/resize-observer';
import { createSignal, type JSX, type ParentProps, Show } from 'solid-js';
import { AgentComposerRegion } from './AgentComposerRegion';

function AgentPanelClearance(
  props: ParentProps<{
    class: string;
    holdsPrompts?: boolean;
  }>
) {
  const sidePanel = useSidePanel();
  return (
    <div
      class={props.class}
      data-holds-prompts={props.holdsPrompts ? '' : undefined}
      style={{
        '--details-clearance': `${sidePanel?.isOpen() && !isTouchDevice() ? SidePanel.FLOATING_CLEARANCE_PX : 0}px`,
      }}
    >
      {props.children}
    </div>
  );
}

/**
 * On touch the split header floats over the session, so banners start below
 * it. The transcript then starts below the banners and must not clear the
 * header again, or its first rows and pinned prompt sit a header lower.
 */
function SessionBanners(props: ParentProps<{ banners?: JSX.Element }>) {
  const panel = useSplitPanel();
  const [stack, setStack] = createSignal<HTMLElement>();
  const size = createElementSize(stack);
  const clearsHeader = () => isTouchDevice() && (size.height ?? 0) > 0;
  return (
    <>
      <div
        class="flex shrink-0 flex-col"
        style={
          clearsHeader()
            ? { 'padding-top': `${panel?.contentOffsetTop() ?? 0}px` }
            : undefined
        }
      >
        <div ref={setStack} class="flex flex-col">
          {props.banners}
        </div>
      </div>
      <Show when={panel} fallback={props.children}>
        {(current) => (
          <SplitPanelContext.Provider
            value={{
              ...current(),
              contentOffsetTop: () =>
                clearsHeader() ? 0 : current().contentOffsetTop(),
            }}
          >
            {props.children}
          </SplitPanelContext.Provider>
        )}
      </Show>
    </>
  );
}

/**
 * Session block frame: floating details side panel, the Changes split,
 * session banners, transcript, and bottom composer region.
 *
 * Session banners sit inside `ChangesSplit`'s flex column so they shrink the
 * transcript instead of pushing the `size-full` split (and its bottom-docked
 * composer) past the pane's `overflow-hidden` edge.
 */
export function AgentBlockLayout(props: {
  sidePanel?: JSX.Element;
  header?: JSX.Element;
  banners?: JSX.Element;
  transcript: JSX.Element;
  composer: JSX.Element;
}) {
  return (
    <div class="size-full overflow-hidden flex @container/agent-session">
      {/* Collapsed by default, like the other conversation-shaped blocks —
        the transcript wants the width; `]` or the header button opens it. */}
      <SidePanel.Layout
        defaultOpen={false}
        persistKey="agent"
        floating
        persistentFloating
      >
        {props.sidePanel}
        {props.header}
        {/* The Changes pane opens beside the transcript; closed, the
            transcript keeps the whole width. */}
        <ChangesSplit>
          <SessionBanners banners={props.banners}>
            <AgentPanelClearance class="flex min-h-0 flex-1 @min-[900px]/agent-session:pr-(--details-clearance)">
              {props.transcript}
            </AgentPanelClearance>
          </SessionBanners>
          {/* The mobile composer owns the bottom accessory; the session
              suppresses app navigation while retaining safe-area padding. */}
          <AgentComposerRegion>
            {/* Home/chat: re-enable pointer events on the accessory
                contribution — the float host is pointer-transparent. */}
            {/* pb matches ChannelInputContainer so the composer sits at
                the same height as the channel input, and like it holds
                the corner prompt while inline on desktop. */}
            <AgentPanelClearance
              holdsPrompts={!isTouchDevice()}
              class="flex w-full justify-center shrink-0 px-4 pb-2.5 pointer-events-auto touch:px-(--mobile-chrome-gutter) touch:pb-0 @min-[900px]/agent-session:pr-(--details-clearance)"
            >
              <div class="macro-message-width mx-auto flex flex-col gap-2">
                {props.composer}
              </div>
            </AgentPanelClearance>
          </AgentComposerRegion>
        </ChangesSplit>
      </SidePanel.Layout>
    </div>
  );
}
