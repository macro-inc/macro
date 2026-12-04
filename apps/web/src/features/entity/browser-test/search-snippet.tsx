import '@app/index.css';
import { TagSetsProvider } from '@app/features/property/tags/tag-sets-context';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import type { SplitManager } from '@components/app/split-layout/layoutManager';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessProvider } from '@core/context/quickAccess/QuickAccessProvider';
import { UserContextProvider } from '@core/context/user';
import { EntityProvider } from '@entity';
import { authKeys } from '@queries/auth/keys';
import { staticChannelDirectory } from '@queries/channel/directory';
import {
  directoryChannel,
  directoryParticipant,
} from '@queries/channel/tests/directory-channel';
import { queryClient } from '@queries/client';
import { MemoryRouter, Route } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { type ComponentProps, createSignal, For } from 'solid-js';
import { render } from 'solid-js/web';
import { ListEntity, ListLayoutProvider } from '../composed/ListEntity';
import type { NarrowLayoutVariant } from '../composed/list-entity/shared';
import { SearchContentHitRow } from '../extractors-search/search-content-hit-row';
import type {
  CalendarEventEntity,
  CallEntity,
  ChannelMessageEntity,
  DocumentEntity,
} from '../types/entity';
import type { ContentHitData, WithSearch } from '../types/search';

const SENT_AT = '2026-11-01T10:00:00Z';
const VIEWER = 'macro|viewer@example.com';
const SENDER = 'macro|sender@example.com';

/** The viewer's DM with the sender, so opening it needs no lookup. */
const directMessage = directoryChannel('dm-sender', {
  channelType: 'direct_message',
  participants: [VIEWER, SENDER].map((id) => directoryParticipant(id)),
});

/** What each press opened, in order: a row, or a split the split manager was
 * asked for. */
const [opened, setOpened] = createSignal<string[]>([]);
const record = (what: string) => setOpened((all) => [...all, what]);

setGlobalSplitManager({
  splits: () => [],
  openWithSplit: (
    content: { id: string },
    options?: { preferNewSplit?: boolean }
  ) => {
    record(`split-${content.id}${options?.preferNewSplit ? '-beside' : ''}`);
    return { status: 'opened', split: { id: 'split' } };
  },
  preloadContent: () => {},
} as unknown as SplitManager);

/** A message found by a word inside the link it shares: the highlight splits
 * the URL, so markdown would link only the part before it. Its sender is a
 * guest, labelled about as wide as a first name; the fixture has no user
 * records, so a Macro sender would show as a whole email. */
const message: WithSearch<ChannelMessageEntity> = {
  id: 'channel-1',
  type: 'channel_message',
  name: 'Design review',
  ownerId: VIEWER,
  channelId: 'channel-1',
  channelName: 'Design review',
  channelType: 'private',
  messageId: 'message-1',
  senderId: 'guest-1',
  content: 'https://app.sketchpad.example/file/0ABC',
  updatedAt: SENT_AT,
  search: {
    nameHighlight: null,
    senderHighlightTerms: null,
    source: 'service',
    contentHitData: [
      {
        type: 'channel',
        id: 'message-1',
        content: 'https://app.<macro_em>sketchpad</macro_em>.example/file/0ABC',
        senderId: 'guest-1',
        sentAt: SENT_AT,
        location: { type: 'channel', messageId: 'message-1' },
      },
    ],
  },
};

/** A message found by a word far into its text, past what a phone row shows
 * from the start, in a channel with a long name. */
function farMatchMessage(
  id: string,
  content: string,
  highlighted: string
): WithSearch<ChannelMessageEntity> {
  return {
    ...message,
    id,
    channelName: 'Quarterly planning and launch coordination',
    messageId: id,
    content,
    search: {
      ...message.search,
      contentHitData: [
        {
          type: 'channel',
          id,
          content: highlighted,
          senderId: 'guest-1',
          sentAt: SENT_AT,
          location: { type: 'channel', messageId: id },
        },
      ],
    },
  };
}

const MENTION =
  '<m-user-mention>{"userId":"macro|sam@example.com","email":"sam@example.com","displayName":"Sam Lee"}</m-user-mention>';
const farMatch = farMatchMessage(
  'message-far',
  'Notes from the planning review on Tuesday, with the open questions about staffing and launch timing, and the full write-up at https://wiki.example/pages/Velvet_Quokka_Parade',
  'Notes from the planning review on Tuesday, with the open questions about staffing and launch timing, and the full write-up at https://wiki.example/pages/Velvet_<macro_em>Quokka</macro_em>_Parade'
);
const farMatchAfterMention = farMatchMessage(
  'message-mention',
  `${MENTION} asked whether the second draft of the quarterly roadmap covers hiring`,
  `${MENTION} asked whether the second draft of the quarterly <macro_em>roadmap</macro_em> covers hiring`
);

/** A message from a Macro user, whose picture can open a DM with them. */
const authorMessage: WithSearch<ChannelMessageEntity> = {
  ...message,
  id: 'message-author',
  messageId: 'message-author',
  senderId: SENDER,
  search: {
    ...message.search,
    contentHitData: [
      {
        type: 'channel',
        id: 'message-author',
        content: 'https://app.<macro_em>sketchpad</macro_em>.example/file/0ABC',
        senderId: SENDER,
        sentAt: SENT_AT,
        location: { type: 'channel', messageId: 'message-author' },
      },
    ],
  },
};

/** A document found by a word inside the link its name holds. */
const documentResult: WithSearch<DocumentEntity> = {
  id: 'document-1',
  type: 'document',
  name: 'Roadmap https://app.planbook.example/roadmap',
  ownerId: 'macro|viewer@example.com',
  fileType: 'md',
  updatedAt: SENT_AT,
  search: {
    nameHighlight:
      'Roadmap https://app.<macro_em>planbook</macro_em>.example/roadmap',
    senderHighlightTerms: null,
    source: 'service',
    contentHitData: null,
  },
};

/** A call found by a word inside the link its name holds. */
const callResult: WithSearch<CallEntity> = {
  id: 'call-1',
  type: 'call',
  name: 'Standup https://meet.dialtone.example/r/42',
  ownerId: 'macro|viewer@example.com',
  updatedAt: SENT_AT,
  isActive: false,
  status: 'ATTENDED',
  attended: true,
  participantIds: [],
  search: {
    nameHighlight:
      'Standup https://meet.<macro_em>dialtone</macro_em>.example/r/42',
    senderHighlightTerms: null,
    source: 'service',
    contentHitData: null,
  },
};

/** A passage of a call's transcript, said by someone else. */
const speakerHit: ContentHitData = {
  type: 'call_record',
  id: 'segment-1',
  content: 'we ship the <macro_em>roadmap</macro_em> next week',
  senderId: SENDER,
  sentAt: SENT_AT,
  videoSeconds: 42,
  location: {
    type: 'call_record',
    callId: 'call-2',
    transcriptId: 'transcript-1',
  },
};

/** A call found by what someone said in its recording. */
const callRecordResult: WithSearch<CallEntity> = {
  id: 'call-2',
  type: 'call',
  name: 'Planning',
  ownerId: VIEWER,
  updatedAt: SENT_AT,
  isActive: false,
  status: 'ATTENDED',
  attended: true,
  participantIds: [],
  search: {
    nameHighlight: null,
    senderHighlightTerms: null,
    source: 'service',
    contentHitData: [speakerHit],
  },
};

/** Calendar events whose last sync (Jan 19) is long before the day they
 * happen. The timed one starts at 07:30 UTC on Dec 25: Dec 24 in Los Angeles,
 * Dec 25 in Tokyo. */
const SYNCED_AT = '2026-01-19T10:00:00Z';
const NO_SEARCH_MATCH = {
  nameHighlight: null,
  senderHighlightTerms: null,
  source: 'service',
  contentHitData: null,
} as const;
const timedEvent: WithSearch<CalendarEventEntity> = {
  id: 'event-timed',
  type: 'calendar_event',
  name: 'Late dinner',
  ownerId: 'macro|viewer@example.com',
  status: 'confirmed',
  isReadOnly: false,
  time: {
    kind: 'timed',
    startsAt: '2026-12-25T07:30:00Z',
    endsAt: '2026-12-25T09:00:00Z',
  },
  updatedAt: SYNCED_AT,
  search: NO_SEARCH_MATCH,
};
const allDayEvent: WithSearch<CalendarEventEntity> = {
  id: 'event-all-day',
  type: 'calendar_event',
  name: 'Holiday',
  ownerId: 'macro|viewer@example.com',
  status: 'confirmed',
  isReadOnly: false,
  time: { kind: 'allDay', startDate: '2026-12-24', endDate: '2026-12-25' },
  updatedAt: SYNCED_AT,
  search: NO_SEARCH_MATCH,
};

/** A further match listed under a result's Show more. */
const contentHit: ContentHitData = {
  content: 'notes in https://docs.<macro_em>planbook</macro_em>.example/d/1',
};

type FixtureRowProps = {
  name: string;
  width: string;
  layout: NarrowLayoutVariant;
  entity: ComponentProps<typeof ListEntity>['entity'];
  onOpen: (what: string) => void;
};

/** One search row in a list of the given width and narrow layout. */
function FixtureRow(props: FixtureRowProps) {
  const [ref, setRef] = createSignal<HTMLElement>();
  return (
    <section
      data-testid={`list-${props.name}`}
      ref={setRef}
      class={props.width}
    >
      <ListLayoutProvider ref={ref} narrowLayout={props.layout}>
        <ListEntity
          entity={props.entity}
          onClick={(event) =>
            props.onOpen(`row-${props.name}${event.shiftKey ? '-beside' : ''}`)
          }
        />
      </ListLayoutProvider>
    </section>
  );
}

/** Search rows for the message, the document, the calls (one found in its
 * recording) and calendar events, wide, narrow and single line, a content hit
 * row, messages matched far into their text, and a message from a Macro user,
 * each recording what a press opened. */
function Fixture() {
  // Under 512px rows are narrow; phone search lists single-line rows edge to
  // edge.
  const lists = [
    { name: 'narrow', width: 'w-[480px]', layout: 'inbox', entity: message },
    {
      name: 'single-line',
      width: 'w-[480px]',
      layout: 'single-line',
      entity: message,
    },
    { name: 'wide', width: 'w-[900px]', layout: 'inbox', entity: message },
    {
      name: 'phone',
      width: '-mx-8 w-screen',
      layout: 'single-line',
      entity: message,
    },
    {
      name: 'title-single-line',
      width: 'w-[480px]',
      layout: 'single-line',
      entity: documentResult,
    },
    {
      name: 'title-wide',
      width: 'w-[900px]',
      layout: 'inbox',
      entity: documentResult,
    },
    {
      name: 'call-narrow',
      width: 'w-[480px]',
      layout: 'inbox',
      entity: callResult,
    },
    {
      name: 'call-wide',
      width: 'w-[900px]',
      layout: 'inbox',
      entity: callResult,
    },
    {
      name: 'call-record-wide',
      width: 'w-[900px]',
      layout: 'inbox',
      entity: callRecordResult,
    },
    {
      name: 'author-narrow',
      width: 'w-[480px]',
      layout: 'inbox',
      entity: authorMessage,
    },
    {
      name: 'author-single-line',
      width: 'w-[480px]',
      layout: 'single-line',
      entity: authorMessage,
    },
    {
      name: 'author-wide',
      width: 'w-[900px]',
      layout: 'inbox',
      entity: authorMessage,
    },
  ] as const;
  // Below the rows above, so they keep their place on screen. Phone Search
  // lists full-text results in the standard narrow layout.
  const eventLists = [
    {
      name: 'event-phone',
      width: '-mx-8 w-screen',
      layout: 'standard',
      entity: timedEvent,
    },
    {
      name: 'all-day-event-phone',
      width: '-mx-8 w-screen',
      layout: 'standard',
      entity: allDayEvent,
    },
    {
      name: 'event-narrow',
      width: 'w-[480px]',
      layout: 'standard',
      entity: timedEvent,
    },
    {
      name: 'event-single-line',
      width: 'w-[480px]',
      layout: 'single-line',
      entity: timedEvent,
    },
    {
      name: 'event-wide',
      width: 'w-[900px]',
      layout: 'standard',
      entity: timedEvent,
    },
  ] as const;
  const farMatchLists = [
    {
      name: 'far-phone',
      width: '-mx-8 w-screen',
      layout: 'standard',
      entity: farMatch,
    },
    {
      name: 'far-single-line-phone',
      width: '-mx-8 w-screen',
      layout: 'single-line',
      entity: farMatch,
    },
    {
      name: 'mention-phone',
      width: '-mx-8 w-screen',
      layout: 'standard',
      entity: farMatchAfterMention,
    },
    {
      name: 'far-narrow',
      width: 'w-[480px]',
      layout: 'standard',
      entity: farMatch,
    },
    {
      name: 'far-inbox',
      width: 'w-[480px]',
      layout: 'inbox',
      entity: farMatch,
    },
    { name: 'far-wide', width: 'w-[900px]', layout: 'inbox', entity: farMatch },
  ] as const;

  return (
    <main class="flex flex-col gap-6 bg-page p-8 text-ink">
      <For each={lists}>
        {(list) => <FixtureRow {...list} onOpen={record} />}
      </For>
      <div class="flex gap-6">
        <section data-testid="content-hit" class="w-[600px] shrink-0">
          <SearchContentHitRow
            hit={contentHit}
            onClick={() => record('content-hit')}
          />
        </section>
        <section data-testid="list-speaker-hit" class="w-[400px] shrink-0">
          <SearchContentHitRow
            hit={speakerHit}
            onClick={(event) =>
              record(`row-speaker-hit${event.shiftKey ? '-beside' : ''}`)
            }
          />
        </section>
      </div>
      <For each={eventLists}>
        {(list) => <FixtureRow {...list} onOpen={record} />}
      </For>
      <For each={farMatchLists}>
        {(list) => <FixtureRow {...list} onOpen={record} />}
      </For>
      <output aria-label="Opened">{opened().join(',')}</output>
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
                directory={staticChannelDirectory(() => [directMessage])}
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
