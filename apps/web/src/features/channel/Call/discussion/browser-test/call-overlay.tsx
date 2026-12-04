import {
  CallVolumeProvider,
  useCallVolumeOptional,
} from '../../context/call-volume';
import { CallFullscreenProvider } from '../../views/call-fullscreen-host';
import '@app/index.css';

const MainCallOverlay = lazy(async () => ({
  default: (await import('virtual:baseline-call-overlay')).CallOverlay,
}));

import { MeetingCopyButton } from '@app/features/meetings/components/meeting-copy-button';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { BlockOrchestrator } from '@core/orchestrator';
import { lazy } from '@core/util/lazy';
import { EntityProvider } from '@entity';
import { Popover } from '@kobalte/core/popover';
import type { NotificationSource } from '@notifications';
import { authKeys, type UserInfoData } from '@queries/auth/user-info';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider } from '@thisbeyond/solid-dnd';
import { ImperativeDialogHost } from '@ui';
import { createSignal, Match, Show, Suspense, Switch } from 'solid-js';
import { Dynamic, render } from 'solid-js/web';
import { ChannelTabProvider } from '../../../Channel/ChannelTabContext';
import type { ChannelTabId } from '../../../Channel/channel-tabs';
import { useCallContext } from '../../CallContext';
import { CallOverlay } from '../../CallOverlay';
import { ActiveCallHeader } from '../../views/ActiveCallHeader';
import { ActiveCallPopover } from '../../views/ActiveCallPopover';
import { CallMiniPlayer } from '../../views/CallMiniPlayer';
import { RecordingConsentHost } from '../../views/RecordingConsentHost';
import { CallDiscussionContent } from '../CallDiscussionContent';

function SeedVolume() {
  const volumes = useCallVolumeOptional();
  const call = useCallContext();
  if (new URLSearchParams(location.search).get('mutedForYou') === 'true') {
    for (const participant of call.remoteParticipants().values())
      volumes?.set(participant, 0);
  }
  return null;
}

applyTheme(
  new URLSearchParams(location.search).get('themeId') ??
    (new URLSearchParams(location.search).get('theme') === 'light'
      ? 'Macro Light'
      : 'Macro Dark')
);
document.documentElement.dataset.touchDevice = String(isTouchDevice());
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: 'macro|me@example.com',
  permissions: [],
} as unknown as UserInfoData);
const notifications = {
  notificationsByEntity: () => ({}),
  bulkMarkAsRead: async () => undefined,
} as unknown as NotificationSource;
const blocks = {} as BlockOrchestrator;

function Fixture() {
  const [surfaceOverride, setSurfaceOverride] = createSignal(false);
  const [away, setAway] = createSignal(false);
  const activePin = useCallContext().pin.activePin;
  useHotKeyRoot();
  const [tab, setTab] = createSignal<ChannelTabId>('call');
  const params = new URLSearchParams(location.search);
  return (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <EntityProvider>
            <UserContextProvider>
              <EmailLinksContextProvider>
                <ChannelDirectoryProvider
                  directory={staticChannelDirectory(() => [])}
                >
                  <QuickAccessProvider>
                    <GlobalAppStateProvider
                      notificationSource={notifications}
                      blockOrchestrator={blocks}
                    >
                      <DragDropProvider>
                        <ChannelTabProvider
                          activeTab={tab}
                          setActiveTab={setTab}
                        >
                          {/* `refresh=off` hides it: it sits over the
                              Recording pill, which a preview taps. */}
                          <Show when={params.get('refresh') !== 'off'}>
                            <button
                              class="absolute top-0 left-0 z-50"
                              onClick={() =>
                                queryClient.refetchQueries({ type: 'all' })
                              }
                            >
                              Refresh discussion
                            </button>
                          </Show>
                          <Show when={params.has('miniPlayerFocus') && !away()}>
                            <button
                              class="absolute top-0 right-0 z-50"
                              onClick={() => setAway(true)}
                            >
                              Leave call view
                            </button>
                          </Show>
                          <ImperativeDialogHost />
                          <CallVolumeProvider>
                            <SeedVolume />
                            <CallFullscreenProvider
                              callId={() => 'fixture-call'}
                            >
                              <RecordingConsentHost />
                              <Show when={!useCallContext().isInCall()}>
                                <p class="p-4 text-ink">You left the call</p>
                              </Show>
                              <main
                                class="h-screen bg-page text-ink"
                                data-call-pin={activePin() ? 'pinned' : 'auto'}
                              >
                                <Show when={params.get('headerWidth')}>
                                  {(width) => (
                                    <header
                                      class="@container/channel-header"
                                      style={{ width: `${width()}px` }}
                                    >
                                      <div class="flex items-center gap-3 p-2">
                                        <span class="min-w-0 flex-1 truncate">
                                          Call channel
                                        </span>
                                        <ActiveCallHeader channelId="00000000-0000-7000-8000-00000000c0c0" />
                                      </div>
                                    </header>
                                  )}
                                </Show>
                                <Suspense>
                                  <Switch>
                                    <Match
                                      when={
                                        params.get('surface') === 'player' ||
                                        away()
                                      }
                                    >
                                      <CallMiniPlayer
                                        onCollapse={() => {}}
                                        onOpenCall={() => setAway(false)}
                                      />
                                    </Match>
                                    <Match
                                      when={
                                        params.get('surface') === 'popover' &&
                                        !surfaceOverride()
                                      }
                                    >
                                      <Popover open>
                                        <Popover.Anchor>
                                          <span class="absolute top-20 left-20">
                                            Call
                                          </span>
                                        </Popover.Anchor>
                                        <ActiveCallPopover
                                          onOpenCall={() =>
                                            setSurfaceOverride(true)
                                          }
                                          onShowPlayer={() => {}}
                                        />
                                      </Popover>
                                    </Match>
                                    <Match when={true}>
                                      <Dynamic
                                        component={
                                          params.get('baseline') === 'main'
                                            ? MainCallOverlay
                                            : CallOverlay
                                        }
                                        onLeave={() => undefined}
                                        showTeamSharing={params.has('sharing')}
                                        footerLeading={
                                          params.has('footer') ? (
                                            <MeetingCopyButton
                                              url="https://example.com/meeting"
                                              onCopy={async () => undefined}
                                            />
                                          ) : undefined
                                        }
                                        sharingChannelName={
                                          params.get('sharing') === 'private'
                                            ? undefined
                                            : 'Engineers'
                                        }
                                        showChat={params.get('chat') !== 'off'}
                                        discussion={{
                                          label: () => undefined,
                                          opensByDefault: () =>
                                            params.get('view') === 'panel',
                                          hasUpdates: () =>
                                            params.get('unread') === 'true',
                                          render: (panel) => (
                                            <CallDiscussionContent
                                              access={{ kind: 'member' }}
                                              discussion={() => ({
                                                kind: 'channel_thread',
                                                channel_id:
                                                  '00000000-0000-7000-8000-00000000c0c0',
                                                root_id:
                                                  '00000000-0000-7000-8000-0000000ca110',
                                              })}
                                              panel={panel}
                                              onViewChannel={() => undefined}
                                            />
                                          ),
                                        }}
                                      />
                                    </Match>
                                  </Switch>
                                </Suspense>
                              </main>
                              <ToastRegion />
                            </CallFullscreenProvider>
                          </CallVolumeProvider>
                        </ChannelTabProvider>
                      </DragDropProvider>
                    </GlobalAppStateProvider>
                  </QuickAccessProvider>
                </ChannelDirectoryProvider>
              </EmailLinksContextProvider>
            </UserContextProvider>
          </EntityProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  );
}
const root = document.getElementById('root');
if (root)
  render(
    () => (
      <MemoryRouter>
        <Route path="*" component={Fixture} />
      </MemoryRouter>
    ),
    root
  );
