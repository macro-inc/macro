import '@app/index.css';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { useHotKeyRoot } from '@core/hotkey/hotkeys';
import type { BlockOrchestrator } from '@core/orchestrator';
import { EntityProvider } from '@entity';
import type { NotificationSource } from '@notifications';
import { authKeys, type UserInfoData } from '@queries/auth/user-info';
import { staticChannelDirectory } from '@queries/channel/directory';
import { channelKeys } from '@queries/channel/keys';
import { queryClient } from '@queries/client';
import {
  getMessageTimelineQueryKey,
  insertTopLevelMessageIntoMessageTimeline,
  type MessageTimelineData,
} from '@queries/messages/timeline';
import type { ApiChannelParticipant } from '@service-storage/client';
import type { MessageListItem } from '@service-storage/messages';
import { QueryClientProvider } from '@tanstack/solid-query';
import { DragDropProvider } from '@thisbeyond/solid-dnd';
import { createSignal, Suspense } from 'solid-js';
import { render } from 'solid-js/web';
import { CallProvider } from '../../Call/CallContext';
import { Channel } from '../Channel';
import { ChannelTabProvider } from '../ChannelTabContext';
import type { ChannelTabId } from '../channel-tabs';
import { CHANNEL_ID, MEMBERS, VIEWER } from './synthetic-channel';

// Only the app's data boundary is replaced; the channel and its find are real.
const NO_NOTIFICATIONS = {
  notificationsByEntity: () => ({}),
  bulkMarkAsRead: async () => undefined,
} as unknown as NotificationSource;
const NO_BLOCKS = {} as BlockOrchestrator;

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  authenticated: true,
  id: VIEWER,
  permissions: [],
} as unknown as UserInfoData);
const participants: ApiChannelParticipant[] = MEMBERS.map((user_id) => ({
  channel_id: CHANNEL_ID,
  user_id,
  role: 'member',
  joined_at: '2025-01-01T00:00:00Z',
}));
queryClient.setQueryData(
  channelKeys.participants(CHANNEL_ID).queryKey,
  participants
);

const parent = { type: 'channel', id: CHANNEL_ID } as const;

/** Test hooks: what a realtime frame would put in the channel. */
declare global {
  interface Window {
    findFixture: { insertMessage: (message: MessageListItem) => void };
  }
}
window.findFixture = {
  insertMessage: (message) =>
    queryClient.setQueryData<MessageTimelineData>(
      getMessageTimelineQueryKey(parent, null),
      (data) => insertTopLevelMessageIntoMessageTimeline(data, message)
    ),
};

function Fixture() {
  useHotKeyRoot();
  const [tab, setTab] = createSignal<ChannelTabId>('messages');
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
                  <CallProvider>
                    <QuickAccessProvider>
                      <GlobalAppStateProvider
                        notificationSource={NO_NOTIFICATIONS}
                        blockOrchestrator={NO_BLOCKS}
                      >
                        <DragDropProvider>
                          <ChannelTabProvider
                            activeTab={tab}
                            setActiveTab={setTab}
                          >
                            <main class="flex h-screen min-h-0 flex-col bg-page text-ink">
                              <Suspense fallback={null}>
                                <div class="flex min-h-0 flex-1 flex-col">
                                  <Channel
                                    channelId={CHANNEL_ID}
                                    autofocus={false}
                                  />
                                </div>
                              </Suspense>
                            </main>
                          </ChannelTabProvider>
                        </DragDropProvider>
                      </GlobalAppStateProvider>
                    </QuickAccessProvider>
                  </CallProvider>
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
if (root) render(() => <Fixture />, root);
