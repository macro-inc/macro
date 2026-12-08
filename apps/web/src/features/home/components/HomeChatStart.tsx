import {
  useViewShell,
  ViewShell,
  ViewSidebar,
} from '@app/components/view-shell';
import { ConnectorsOutageBanner } from '@app/features/settings/connections/outage-banner';
import { DragDropWrapper } from '@core/component/AI/component/DragDrop';
import { ChatInputProvider } from '@core/component/AI/context';
import { Skeleton } from '@ui';
import { Show, Suspense } from 'solid-js';
import { HomeAgentComposer } from '../home-agent-composer';

/** Desktop Home's idle pane: the agent composer, nothing below it. */
export function HomeChatStart() {
  const shell = useViewShell();
  const showHomeTopBar = () =>
    shell.aside.isCollapsed() || shell.aside.isOverlay();
  return (
    <ChatInputProvider>
      <Show when={showHomeTopBar()}>
        <ViewShell.TopBar>
          <ViewSidebar.Title caret={false}>Home</ViewSidebar.Title>
        </ViewShell.TopBar>
      </Show>
      <DragDropWrapper class="relative min-h-0 min-w-0 flex-1 overflow-y-auto px-6">
        <div class="flex h-full min-h-0 min-w-0 flex-col">
          {/*
            Agents new conversation sits under ViewShell.TopBar (h-12) and
            anchors the greeting above center with .newchat padding 24/64. Home only renders that bar
            when the list is collapsed, so reserve the same offset here.
          */}
          <Show when={!showHomeTopBar()}>
            <div
              class="h-12 shrink-0"
              aria-hidden="true"
              data-home-composer-topbar-align=""
            />
          </Show>
          {/*
            The outage notice sits in the space above the composer, a row that
            never shrinks below 40% - 60px and grows only for a notice taller
            than that, so dismissing it leaves the composer where it is. The
            track matches `.newchat` in agents-view.css.
          */}
          <div
            class="mx-auto grid min-h-64 min-w-0 w-full max-w-180 flex-1 grid-cols-1 grid-rows-[minmax(max(0px,calc(40%-60px)),auto)_auto_1fr] pt-6 pb-16"
            data-home-composer-align="agents"
          >
            <div class="min-w-0">
              <ConnectorsOutageBanner dismissible />
            </div>
            <div class="min-w-0">
              <Suspense
                fallback={
                  <Skeleton.Root label="Loading composer">
                    <Skeleton.Box radius="xl" class="min-h-24 w-full" />
                  </Skeleton.Root>
                }
              >
                <HomeAgentComposer autoFocus={false} />
              </Suspense>
            </div>
            <div />
          </div>
        </div>
      </DragDropWrapper>
    </ChatInputProvider>
  );
}
