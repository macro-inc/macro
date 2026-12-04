import '@app/index.css';
import { TagSetsProvider } from '@app/features/property/tags/tag-sets-context';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { EntityProvider } from '@entity';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { ListEntity, ListLayoutProvider } from '../composed/ListEntity';
import type { ChannelEntity } from '../types/entity';
import type { WithSearch } from '../types/search';

const VIEWER = 'macro|viewer@example.com';
const MEMBER = 'macro|ana@example.com';
const SENDER = 'macro|ben@example.com';

/** A channel found by a member's address that its name doesn't show, with or
 * without a latest message, as Search lists them. */
function channelFound(
  id: string,
  name: string,
  latestMessage?: string
): WithSearch<ChannelEntity> {
  const message = latestMessage && {
    messageId: `${id}-message`,
    content: latestMessage,
    senderId: SENDER,
    createdAt: '2026-11-01T10:00:00Z',
    mentions: [],
  };
  return {
    id,
    name,
    ownerId: VIEWER,
    type: 'channel',
    channelType: 'public',
    participantIds: [VIEWER, MEMBER, SENDER],
    ...(message ? { latestMessage: message, latestRootMessage: message } : {}),
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: null,
      source: 'local',
      memberAddress: 'ana@example.com',
    },
  };
}

const channels = [
  channelFound('launch', 'Launch', 'Shipping on Friday'),
  channelFound('roadmap', 'Roadmap'),
  channelFound('planning', 'Quarterly planning and launch coordination'),
];

/** One list of the found channels; under 512px its rows are narrow, single
 * line as on Search. */
function FixtureList(props: { name: string; width: string }) {
  const [ref, setRef] = createSignal<HTMLElement>();
  return (
    <section
      data-testid={`list-${props.name}`}
      ref={setRef}
      class={props.width}
    >
      <ListLayoutProvider ref={ref} narrowLayout="single-line">
        <For each={channels}>
          {(channel) => <ListEntity entity={channel} onClick={() => {}} />}
        </For>
      </ListLayoutProvider>
    </section>
  );
}

function Fixture() {
  return (
    <main class="flex flex-col gap-6 bg-page p-8 text-ink">
      <FixtureList name="wide" width="w-[900px]" />
      <FixtureList name="narrow" width="w-[480px]" />
    </main>
  );
}

queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: VIEWER,
  email: 'viewer@example.com',
  authenticated: true,
});

render(
  () => (
    <QueryClientProvider client={queryClient}>
      <AnalyticsContextProvider>
        <PosthogProvider>
          <EntityProvider>
            <UserContextProvider>
              <ChannelDirectoryProvider
                directory={staticChannelDirectory(() => [])}
              >
                <EmailLinksContextProvider>
                  <QuickAccessProvider>
                    <MobileSettingsProvider>
                      <TagSetsProvider tagSets={() => []}>
                        <MemoryRouter>
                          <Route path="*" component={Fixture} />
                        </MemoryRouter>
                      </TagSetsProvider>
                    </MobileSettingsProvider>
                  </QuickAccessProvider>
                </EmailLinksContextProvider>
              </ChannelDirectoryProvider>
            </UserContextProvider>
          </EntityProvider>
        </PosthogProvider>
      </AnalyticsContextProvider>
    </QueryClientProvider>
  ),
  document.getElementById('root')!
);
