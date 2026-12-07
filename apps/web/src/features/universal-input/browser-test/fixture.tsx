import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import type { EditorControls } from '@core/component/LexicalMarkdown/builder/types';
import type {
  Bucket,
  ItemForBucket,
  ItemsForBuckets,
  QuickAccessItem,
  QuickAccessList,
  QuickAccessListOptions,
} from '@core/context/quickAccess/types';
import { attachGlobalDOMScope, useHotKeyRoot } from '@core/hotkey/hotkeys';
import { fireAndForget } from '@core/util/fireAndForget';
import { $createUserMentionNode } from '@macro-inc/lexical-core';
import { authKeys } from '@queries/auth/keys';
import { useContactRecipientSource } from '@queries/contacts/recipient-source';
import { routeCatalogQueries } from '@queries/properties/catalog/fixture-routes';
import { ComposerSurface } from '@ui';
import { $createParagraphNode, $createTextNode, $getRoot } from 'lexical';
import type { ComponentProps } from 'solid-js';
import { createEffect, on, onCleanup } from 'solid-js';
import { buildAgentRoster } from '../../agents-view/core/roster';
import { createDocumentComposerTags } from '../../block-md/util/documentComposerProperties';
import { CommandMenu } from '../../command/CommandMenu';
import { MobileSearchInput } from '../../command/mobile/MobileSearchInput';
import { MobileSearchResults } from '../../command/mobile/MobileSearchResults';
import { SearchState } from '../../command/mobile/mobileSearchState';
import { CommandState } from '../../command/state';
import type { CommandMenuItem } from '../../command/useCommandItems';
import { CommandResults } from '../../command/views/command-results';
import { ComposeSubjectField } from '../../email-compose/components/compose-subject-field';
import {
  CLEAR_SEARCH_HOTKEY,
  SearchbarInput,
} from '../../next-soup/soup-view/filters-bar/soup-view-search-bar';
import { parsePropertyDraft } from '../../property/utils/parse-property-draft';
import type { InputLayoutParts } from '../context/capabilities';
import { InputInferenceError } from '../core/failure';
import { searchDraftText, searchNeedsWord } from '../core/search';
import { SearchDraft } from '../views/search-draft';
import { globalSearchRequests } from './global-search-service-fixture';
import {
  type InputPeople,
  InputReferenceFixture,
  referenceSearchFields,
  seedInputReferences,
} from './input-reference-fixture';
import {
  openedSearchResult,
  setOpenedSearchResult,
} from './search-app-fixture';
import { fixtureSearchFields } from './search-extractions-fixture';
import '@fontsource-variable/inter';
import '../../../index.css';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { ChannelDirectoryProvider } from '@core/context/channels';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { QuickAccessContextProvider } from '@core/context/quickAccess/context';
import { createPersonList } from '@core/context/quickAccess/person-list';
import type { QuickAccessContextValue } from '@core/context/quickAccess/types';
import { UserContextProvider } from '@core/context/user';
import { matchesTokenSubsequences } from '@core/util/string';
import { staticChannelDirectory } from '@queries/channel/directory';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal, Show } from 'solid-js';
import { DraftEditor } from '../components/draft-editor';
import type { InputDisplay } from '../context/capabilities';
import type { InputSession } from '../context/input-session';
import {
  emptyDraft,
  type Intent,
  intents,
  type Submission,
} from '../core/input';
import { type Recipient, resolveRecipients } from '../core/recipients';
import { draftEventProblem } from '../event-schedule';
import { followDraftEdits } from '../primitives/follow-draft-edits';
import { createUniversalInput } from '../primitives/universal-input';
import { UniversalComposer } from '../views/universal-composer';
import {
  getGraphqlSoupCacheHost,
  registerContactFixture,
} from './contact-directory-fixture';
import {
  seedTaskReferences,
  TaskReferenceFixture,
  type TaskValues,
} from './task-reference-fixture';

const FIXTURE_VIEWER = 'macro|viewer@example.com';

const [commandSubmissions, setCommandSubmissions] = createSignal<Submission[]>(
  []
);
const [commandInferences, setCommandInferences] = createSignal(0);

function FixtureLayout(parts: InputLayoutParts) {
  return (
    <>
      <div class="space-y-3">
        <ComposerSurface as="div" data-testid="universal-input-surface">
          {parts.editor}
        </ComposerSurface>
        {parts.fields}
      </div>
      {parts.result}
    </>
  );
}

/**
 * The Search field with operators inside a header that clips what overflows
 * it, as a split header does, listing its suggestion rows above the results
 * as the Search view does. `short` holds them in a box that clips what
 * overflows it without scrolling, as a short split does.
 */
function OperatorSearchbarFixture(props: { short?: boolean }) {
  const [query, setQuery] = createSignal('');
  const [opened, setOpened] = createSignal<string[]>([]);
  const [host, setHost] = createSignal<HTMLElement>();
  const result = (name: string) => (
    <button
      type="button"
      class="block h-8 w-full text-left"
      onClick={() => setOpened((names) => [...names, name])}
    >
      {name}
    </button>
  );
  return (
    <div
      data-testid="operator-split"
      class={props.short ? 'h-60 overflow-hidden' : undefined}
    >
      <div class="relative isolate h-12 overflow-clip border-b border-edge">
        <div class="flex h-full items-center px-2">
          <SearchbarInput
            operators
            suggestionsHost={host}
            label="Operator search"
            value={query()}
            onChange={setQuery}
          />
        </div>
      </div>
      <div ref={setHost} />
      {result('First result')}
      {result('Second result')}
      <div class="h-60" />
      <output data-testid="operator-query">{query()}</output>
      <output data-testid="opened-results">{opened().length}</output>
      <output data-testid="opened-names">{opened().join(',')}</output>
    </div>
  );
}

function SearchbarFixture(props: { clearKey?: boolean }) {
  const [query, setQuery] = createSignal('');
  const [changes, setChanges] = createSignal(0);
  let controls: EditorControls | undefined;
  return (
    <div>
      <SearchbarInput
        label="Standalone search"
        clearCommand={
          props.clearKey ? { hotkey: CLEAR_SEARCH_HOTKEY } : undefined
        }
        value={query()}
        onChange={(value) => {
          setChanges((count) => count + 1);
          setQuery(value);
        }}
        onConnect={(value) => {
          controls = value;
        }}
      />
      <button
        onClick={() => {
          const editor = controls?.getLexical();
          editor?.update(
            () => {
              $getRoot()
                .clear()
                .append(
                  $createParagraphNode().append(
                    $createUserMentionNode({
                      userId: 'macro|julia@macro.com',
                      email: 'julia@macro.com',
                      displayName: 'Julia',
                    }),
                    $createTextNode(' budget')
                  )
                );
              $getRoot().selectEnd();
            },
            { discrete: true }
          );
          controls?.focus();
        }}
      >
        Insert search mention
      </button>
      <button onClick={() => setQuery('externally changed query')}>
        Set external search
      </button>
      <button
        onClick={() =>
          setQuery('comparison <ana@example.com> from:ana@example.com next')
        }
      >
        Set external address search
      </button>
      <output data-testid="standalone-query">{query()}</output>
      <output data-testid="standalone-query-changes">{changes()}</output>
    </div>
  );
}

function PaginationFixture(props: { short: boolean }) {
  const [count, setCount] = createSignal(1);
  const [loading, setLoading] = createSignal(false);
  const [pages, setPages] = createSignal(0);
  const total = props.short ? 4 : 40;
  const items = (): CommandMenuItem[] =>
    Array.from({ length: count() }, (_, index) => ({
      id: `page-item-${index}`,
      kind: 'search',
      bucket: 'search',
      searchText: `Result ${index}`,
      query: `Result ${index}`,
      category: 'all',
      sortTimestamp: 0,
      timestamps: {},
    }));
  return (
    <div>
      <CommandResults
        items={items()}
        selectedIndex={0}
        onSelect={() => {}}
        onItemMouseMove={() => {}}
        scrollSelectedIntoView={false}
        pagination={{
          hasMore: () => count() < total,
          isLoadingMore: loading,
          loadMore: async () => {
            setLoading(true);
            await new Promise((resolve) => setTimeout(resolve, 10));
            setCount((value) => Math.min(value + 2, total));
            setPages((value) => value + 1);
            setLoading(false);
          },
        }}
      />
      <output data-testid="loaded-pages">{pages()}</output>
    </div>
  );
}

function CompactSubjectFixture() {
  const [subject, setSubject] = createSignal('');
  return (
    <ComposeSubjectField compact value={subject()} onChange={setSubject} />
  );
}

function FixtureComposer(
  props: Omit<ComponentProps<typeof UniversalComposer>, 'layout'> & {
    command?: InputSession;
  }
) {
  const tags = createDocumentComposerTags(
    {},
    {
      values: () => parsePropertyDraft(props.state.fields().noteTags),
      onChange: (values) =>
        props.state.edit('noteTags', JSON.stringify(values)),
    }
  );
  return (
    <UniversalComposer
      {...props}
      layout={props.command?.layout ?? FixtureLayout}
      noteTags={tags.composerTags}
      search={(scopeId) => (
        <SearchDraft
          state={props.state}
          actions={props.actions}
          scopeId={scopeId}
          onOpen={(entity, newSplit, location) => {
            props.command?.onNavigate();
            setOpenedSearchResult({
              content: {
                type:
                  entity.type === 'document' ? entity.fileType : entity.type,
                id: entity.id,
              },
              options: {
                referredFrom: 'kommand-menu',
                preferNewSplit: newSplit,
                location,
              },
            });
          }}
        />
      )}
    />
  );
}

/** Real view and controller with deterministic inference and recording-only writes. */
export function UniversalInputFixture(
  props: { embedded?: boolean; command?: InputSession } = {}
) {
  const [searchQueries, setSearchQueries] = createSignal<string[]>([]);
  const records: QuickAccessItem[] = ['Investor update', 'Hiring plan'].map(
    (name, index) => ({
      id: `search-document-${index}`,
      kind: 'entity',
      bucket: 'note',
      searchText: name,
      sortTimestamp: 2 - index,
      timestamps: {},
      data: {
        type: 'document',
        id: `search-document-${index}`,
        name,
        ownerId: 'fixture',
        fileType: 'md',
      },
    })
  );
  records.push({
    id: 'search-agent-session',
    kind: 'entity',
    bucket: 'agent_session',
    searchText: 'How Blowholes Work',
    sortTimestamp: 0,
    timestamps: {},
    data: {
      type: 'agent_session',
      id: 'search-agent-session',
      name: 'How Blowholes Work',
      ownerId: 'fixture',
      botId: 'fixture-agent',
      status: 'idle',
    },
  });

  for (const person of [
    {
      id: 'macro|john@example.com',
      name: 'John Adams',
      email: 'john@example.com',
    },
    {
      id: 'macro|julia@macro.com',
      name: 'Julia Jones',
      email: 'julia@macro.com',
    },
  ])
    records.push({
      id: person.id,
      kind: 'user',
      bucket: 'person',
      data: person,
      searchText: person.name,
      sortTimestamp: 0,
      timestamps: {},
    });
  registerContactFixture(
    records.flatMap((item) => (item.kind === 'user' ? [item.data] : []))
  );
  records.push({
    id: 'sales-channel',
    kind: 'entity',
    bucket: 'channel',
    searchText: 'sales',
    sortTimestamp: 0,
    timestamps: {},
    data: {
      id: 'sales-channel',
      type: 'channel',
      name: 'sales',
      ownerId: 'fixture',
      channelType: 'public',
    },
  });
  records.push({
    id: 'julia-dm',
    kind: 'entity',
    bucket: 'dm',
    searchText: 'Julia direct message',
    sortTimestamp: 0,
    timestamps: {},
    data: {
      id: 'julia-dm',
      type: 'channel',
      name: 'Julia direct message',
      ownerId: 'fixture',
      channelType: 'direct_message',
    },
  });
  // `cache-search` lists rows as the cache's search does: every typed token's
  // letters in order, however far apart, which keeps a long chat title for
  // nearly any short query.
  const cacheSearch = new URLSearchParams(window.location.search).has(
    'cache-search'
  );
  // `stalled-cache` stands for a cache that is starting or changing owner: a
  // typed search stays pending and lists nothing.
  const stalledCache = new URLSearchParams(window.location.search).has(
    'stalled-cache'
  );
  if (cacheSearch)
    records.push({
      id: 'long-chat',
      kind: 'entity',
      bucket: 'chat',
      searchText:
        'Help me plan the design sprint, summarize the meeting notes and list the tasks for next week',
      sortTimestamp: 3,
      timestamps: {},
      data: {
        type: 'chat',
        id: 'long-chat',
        name: 'Help me plan the design sprint, summarize the meeting notes and list the tasks for next week',
        ownerId: 'fixture',
      },
    });
  function useList(): QuickAccessList;
  function useList<B extends Bucket>(
    bucket: B
  ): QuickAccessList<ItemForBucket<B>>;
  function useList<B extends Bucket[]>(
    ...buckets: B
  ): QuickAccessList<ItemsForBuckets<B>>;
  function useList<const B extends readonly Bucket[]>(
    options: QuickAccessListOptions<B>
  ): QuickAccessList<ItemForBucket<B[number]>>;
  function useList(
    ...args: (Bucket | QuickAccessListOptions)[]
  ): QuickAccessList {
    const first = args[0];
    const options = typeof first === 'object' ? first : undefined;
    const buckets = options?.buckets ?? args;
    const enabled = () => options?.enabled?.() ?? true;
    createEffect(() => {
      const query = options?.searchTerm?.() ?? '';
      if (enabled() && query)
        setSearchQueries((previous) =>
          previous.at(-1) === query ? previous : [...previous, query]
        );
    });
    const people = createPersonList({
      scope: () => ({
        userId: 'macro|viewer@example.com',
        host: getGraphqlSoupCacheHost(),
      }),
      search: () => options?.searchTerm?.() ?? '',
      enabled: () =>
        enabled() && (!buckets.length || buckets.includes('person')),
      policy: () => ({ mode: options?.peopleMode ?? 'command', excluded: [] }),
      activity: () => new Map(),
      conversation: () => undefined,
      excluded: () => false,
    });
    const stalled = () =>
      stalledCache && Boolean(options?.searchTerm?.().trim());
    const items = () =>
      enabled() && !stalled()
        ? [
            ...records.filter(
              (record) =>
                record.kind !== 'user' &&
                (!buckets.length || buckets.includes(record.bucket)) &&
                (!cacheSearch ||
                  matchesTokenSubsequences(
                    record.searchText,
                    options?.searchTerm?.() ?? ''
                  ))
            ),
            ...people.items(),
          ]
        : [];
    return {
      items,
      totalCount: () => items().length,
      hasMore: people.hasMore,
      isLoading: people.isLoading,
      isSearching: () => enabled() && stalled(),
      isLoadingMore: people.isLoadingMore,
      error: people.error,
      loadMore: people.loadMore,
    };
  }
  const quickAccess: QuickAccessContextValue = {
    useList,
    usesRecordSelection: () => false,
    usesSearchProjection: () => cacheSearch,
    isLoading: () => false,
    refresh: () => {},
    getById: () => undefined,
    interactionForUser: () => undefined,
  };
  const queryClient = new QueryClient({
    defaultOptions: { queries: { enabled: false, retry: false } },
  });
  // Tag reads wait for a signed-in viewer, then come from the catalog routes.
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: FIXTURE_VIEWER,
    email: 'viewer@example.com',
    authenticated: true,
  });
  onCleanup(
    routeCatalogQueries({
      userId: FIXTURE_VIEWER,
      tagSets: [
        {
          scope: 'user',
          definition: {
            id: 'tags',
            scope: 'user',
            user_id: 'fixture',
            displayName: 'Tags',
            dataType: 'TAG',
            isMultiSelect: true,
            isSystem: false,
            isMetadata: false,
          },
          options: [
            {
              id: 'launch',
              propertyDefinitionId: 'tags',
              displayOrder: 0,
              value: { type: 'string', value: 'Launch' },
            },
          ],
        },
      ],
    })
  );
  const params = new URLSearchParams(window.location.search);
  if (params.has('task-references')) seedTaskReferences(queryClient);
  if (params.has('person-references')) seedInputReferences(queryClient);
  const [inputPeople, setInputPeople] = createSignal<InputPeople>();
  const [taskValues, setTaskValues] = createSignal<TaskValues>();
  if (!props.embedded) {
    useHotKeyRoot();
    attachGlobalDOMScope(document.body);
  }
  const classifyDelay = Number(params.get('classify-delay') ?? 80);
  const extractDelay = Number(params.get('extract-delay') ?? 80);
  const laterExtractDelay = Number(
    params.get('later-extract-delay') ?? extractDelay
  );
  const [classifications, setClassifications] = createSignal(0);
  const [extractions, setExtractions] = createSignal(0);
  const countCommandInference = () =>
    props.command && setCommandInferences((count) => count + 1);
  let focus: (() => void) | undefined;
  const [sent, setSent] = createSignal<Submission[]>([]);
  const [personTargets, setPersonTargets] = createSignal<Recipient[]>([]);
  const [savedEmailDrafts, setSavedEmailDrafts] = createSignal<Submission[]>(
    []
  );
  const [googleConnected, setGoogleConnected] = createSignal(
    !new URLSearchParams(window.location.search).has('disconnected')
  );
  const [agentAction, setAgentAction] = createSignal('');
  const [connections, setConnections] = createSignal(0);
  const people = [
    {
      id: 'macro|john@example.com',
      kind: 'user' as const,
      label: 'John Adams',
      email: 'john@example.com',
    },
    {
      id: 'macro|julia@macro.com',
      kind: 'user' as const,
      label: 'Julia Jones',
      email: 'julia@macro.com',
    },
  ];
  const actions: InputDisplay = {
    search: (fields) =>
      searchDraftText(fields, {
        people: actions.person,
        channels: actions.searchChannels(),
        inboxes: actions.inboxes(),
        names: {
          userId: 'macro|viewer@example.com',
          tag: () => undefined,
          channel: (id) =>
            actions.searchChannels().find((channel) => channel.id === id)
              ?.label,
          inbox: (id) =>
            actions.inboxes().find((inbox) => inbox.id === id)?.email_address,
        },
      }),
    person: (term) =>
      params.has('person-references') ? inputPeople()?.lookup(term) : people,
    createRecipientSource: useContactRecipientSource,
    createMessageSource: useContactRecipientSource,
    messageChannels: () => [],
    searchChannels: () => [
      { id: 'sales-channel', kind: 'channel', label: 'sales' },
      { id: 'julia-dm', kind: 'channel', label: 'Julia direct message' },
    ],
    recipients: (fields, message = false) =>
      resolveRecipients(
        fields.recipients,
        params.has('person-references')
          ? (term) =>
              message
                ? inputPeople()?.destinations(term)
                : inputPeople()?.lookup(term)
          : people,
        !message
      ),
    calendars: () =>
      googleConnected()
        ? [
            {
              id: 'calendar',
              name: 'Personal',
              emailAddress: 'you@example.com',
            },
          ]
        : [],
    selectedCalendar: () =>
      googleConnected() ? { id: 'calendar' } : undefined,
    // `zone` stands in for an account whose calendar zone isn't the device's.
    eventTimeZone: () =>
      params.get('zone') ?? Intl.DateTimeFormat().resolvedOptions().timeZone,
    inboxes: () =>
      googleConnected()
        ? [{ id: 'inbox', email_address: 'you@example.com' }]
        : [],
    selectedInbox: () => (googleConnected() ? { id: 'inbox' } : undefined),
    connectGoogle: async () => {
      setConnections((count) => count + 1);
      setGoogleConnected(true);
    },
    connectingGoogle: () => false,
    roster: () =>
      buildAgentRoster({
        agents: [],
        runtimes: [],
        cursorConnected: false,
        cursorNeedsConnection: true,
      }),
    rosterLoading: () => false,
    aiAgent: () =>
      actions
        .roster()
        .find((agent) => agent.id === (state.fields().botId || 'macro')),
    aiModel: () => state.fields().model || undefined,
    connectAgent: (agent) => setAgentAction(`connect:${agent.id}`),
    createAgent: () => setAgentAction('create'),
    attachmentCount: () => 0,
    clearAttachments: () => {},
  };
  const state = createUniversalInput({
    async classify(text, revision) {
      setClassifications((count) => count + 1);
      countCommandInference();
      await new Promise((r) => setTimeout(r, classifyDelay));
      const intent: Intent =
        intents.find((intent) => intent === params.get('classification')) ??
        (text.toLowerCase().startsWith('email')
          ? 'email'
          : text.toLowerCase().startsWith('dm')
            ? 'message'
            : text.toLowerCase().startsWith('notification')
              ? 'task'
              : text.includes('3pm') || text.includes('at 7')
                ? 'calendar'
                : ['find ', 'search ', 'look for '].some((prefix) =>
                      text.toLowerCase().startsWith(prefix)
                    )
                  ? 'search'
                  : 'note');
      return {
        revision,
        scores: intents.map((i) => ({
          intent: i,
          score:
            intent === 'task' && i === 'note'
              ? 0.65
              : i === intent
                ? intent === 'task'
                  ? 0.66
                  : 0.98
                : 0.01,
        })),
      };
    },
    async extract(text, intent, revision) {
      const delay = extractions() ? laterExtractDelay : extractDelay;
      setExtractions((count) => count + 1);
      countCommandInference();
      await new Promise((r) => setTimeout(r, delay));
      // `extract-fail` stands in for a model that times out or errors.
      if (params.has('extract-fail')) throw new InputInferenceError('timeout');
      return {
        revision,
        intent,
        suggestions: {
          title: intent === 'calendar' ? 'Call John' : text,
          body:
            intent === 'email' || intent === 'message' ? 'I’ll be late' : text,
          subject: 'Running late',
          cc: params.has('copies') ? ['julia@example.com'] : [],
          bcc: params.has('copies') ? ['investor@example.org'] : [],
          recurrence: params.has('recurrence')
            ? {
                frequency: 'WEEKLY' as const,
                interval: 1,
                byDay: ['MO' as const],
                ends: { kind: 'never' as const },
              }
            : null,
          recipients:
            intent === 'email' || intent === 'message'
              ? params.has('person-references')
                ? [text.replace(/^(email|dm)\s+/i, '')]
                : ['John']
              : [],
          start_assumption: text.includes('at 7') ? 'at 7' : null,
          start: text.includes('at 7')
            ? '2026-10-10T19:00'
            : '2026-10-10T15:00',
          end: text.includes('at 7') ? '2026-10-10T20:00' : '2026-10-10T16:00',
          query: text,
          guests:
            intent === 'calendar' && params.has('person-references')
              ? [text.replace(/^invite\s+/i, '')]
              : [],
          ...(intent === 'task' && params.has('task-references')
            ? {
                properties: [
                  {
                    name: 'Assignees',
                    values: [text.replace(/^assign task to /i, '')],
                  },
                ],
              }
            : {}),
          ...(intent === 'search'
            ? params.has('person-references')
              ? referenceSearchFields(text)
              : fixtureSearchFields(text)
            : {}),
        },
      };
    },
    async submit(input) {
      if (params.has('person-references')) {
        const f = input.fields;
        const targets =
          input.intent === 'email'
            ? [f.recipients, f.cc, f.bcc].flatMap(
                (text) =>
                  resolveRecipients(text, actions.person, true).recipients
              )
            : input.intent === 'calendar'
              ? resolveRecipients(f.guests, actions.person, true).recipients
              : actions.recipients(f, true).recipients;
        setPersonTargets(targets);
      }
      setSent((s) => [...s, input]);
      if (props.command) setCommandSubmissions((s) => [...s, input]);
      return { message: `${input.intent} completed` };
    },
    async saveEmailDraft(input) {
      setSavedEmailDrafts((drafts) => [...drafts, input]);
      return { message: 'Email draft saved' };
    },
    validateEmailDraft: (input) => {
      if (!googleConnected()) return 'Connect Google to continue';
      if (
        params.has('person-references') &&
        [input.fields.recipients, input.fields.cc, input.fields.bcc].some(
          (text) =>
            resolveRecipients(text, actions.person, true).unresolved.length
        )
      )
        return 'Choose an unambiguous person';
    },
    validate: (input) => {
      if (input.intent === 'calendar') {
        const problem = draftEventProblem(
          input.fields,
          actions.eventTimeZone()
        );
        if (problem) return problem;
      }
      if (input.intent === 'task' && params.has('task-references')) {
        const result = taskValues()?.(input.fields);
        if (!result || result.unresolved.length)
          return 'Choose an unambiguous assignee';
      }
      if (input.intent === 'search') {
        const draft = actions.search(input.fields);
        if (draft.unresolved.length)
          return `Choose a specific person or channel for ${draft.unresolved.join(', ')}`;
        if (searchNeedsWord(draft.text, draft.bindings))
          return 'Add search text to search by sender or speaker.';
      }
      if (params.has('person-references')) {
        const fields = input.fields;
        const unresolved =
          input.intent === 'email'
            ? [fields.recipients, fields.cc, fields.bcc].flatMap(
                (text) =>
                  resolveRecipients(text, actions.person, true).unresolved
              )
            : input.intent === 'message'
              ? actions.recipients(fields, true).unresolved
              : input.intent === 'calendar'
                ? resolveRecipients(fields.guests, actions.person, true)
                    .unresolved
                : [];
        if (unresolved.length) return 'Choose an unambiguous person';
      }
      return !googleConnected() &&
        (input.intent === 'email' || input.intent === 'calendar')
        ? 'Connect Google to continue'
        : undefined;
    },
    onSubmitted: () => (props.command ? props.command.onComplete() : focus?.()),
    initialDraft: props.command
      ? (props.command.draft ?? { ...emptyDraft(), text: props.command.text })
      : undefined,
  });
  const onDraftEdit = followDraftEdits(state, {
    restored: props.command?.draft !== undefined,
    onTextChange: (text, edit) => props.command?.onTextChange(text, edit),
  });
  createEffect(
    on(
      () => props.command?.text,
      (text) => {
        if (text !== undefined && text !== state.draft().text)
          state.setText(text);
      }
    )
  );
  createEffect(() => props.command?.onSendingChange?.(state.sending()));
  onCleanup(() => props.command?.onSendingChange?.(false));
  createEffect(() => props.command?.onDraftChange?.(state.draft()));
  return (
    <QueryClientProvider client={queryClient}>
      <UserContextProvider>
        <QuickAccessContextProvider value={quickAccess}>
          <EmailLinksContextProvider>
            <ChannelDirectoryProvider
              directory={staticChannelDirectory(() => [])}
            >
              <main
                class={
                  props.command
                    ? 'contents'
                    : props.embedded
                      ? 'min-w-0'
                      : params.has('mobile-search')
                        ? 'relative h-[calc(var(--dvh,1dvh)*100)] overflow-hidden bg-page text-ink'
                        : 'min-h-screen bg-page p-12 text-ink'
                }
              >
                <Show when={params.has('person-references')}>
                  <InputReferenceFixture
                    state={state}
                    onSource={setInputPeople}
                  />
                  <output hidden data-testid="person-targets">
                    {JSON.stringify(personTargets())}
                  </output>
                </Show>
                <Show when={!props.embedded && params.has('mobile-search')}>
                  <button
                    onClick={() => {
                      SearchState.open();
                      document.getElementById('mobile-search-input')?.focus();
                    }}
                  >
                    Open mobile search
                  </button>
                  <FloatRegionHost />
                  <output hidden data-testid="mobile-query">
                    {SearchState.query()}
                  </output>
                  <output hidden data-testid="command-submission-count">
                    {commandSubmissions().length}
                  </output>
                  <output hidden data-testid="last-command-submission">
                    {JSON.stringify(commandSubmissions().at(-1))}
                  </output>
                  <output hidden data-testid="global-search-requests">
                    {JSON.stringify(globalSearchRequests())}
                  </output>
                  <output hidden data-testid="opened-search-result">
                    {JSON.stringify(openedSearchResult())}
                  </output>
                  <Show when={SearchState.isOpen()}>
                    <MobileSearchResults />
                    <FloatRegion region="dock">
                      <div class="flex px-(--mobile-chrome-gutter)">
                        <MobileSearchInput />
                      </div>
                    </FloatRegion>
                  </Show>
                </Show>
                <Show when={!props.embedded && params.has('searchbar')}>
                  <SearchbarFixture clearKey={params.has('clear-key')} />
                </Show>
                <Show
                  when={!props.embedded && params.has('operator-searchbar')}
                >
                  <OperatorSearchbarFixture short={params.has('short')} />
                </Show>
                <Show when={!props.embedded && params.has('pagination')}>
                  <PaginationFixture short={params.has('short')} />
                </Show>
                <Show when={!props.embedded && params.has('compact-subject')}>
                  <CompactSubjectFixture />
                </Show>
                <Show when={!props.embedded && params.has('command-menu')}>
                  <button onClick={CommandState.open}>Open Command K</button>
                  <CommandMenu />
                  <output data-testid="command-submission-count">
                    {commandSubmissions().length}
                  </output>
                  <output data-testid="last-command-submission">
                    {JSON.stringify(commandSubmissions().at(-1))}
                  </output>
                  <output data-testid="command-inference-count">
                    {commandInferences()}
                  </output>
                </Show>
                <Show when={!params.has('mobile-search') || props.embedded}>
                  <div
                    class={props.command ? 'contents' : 'mx-auto max-w-180'}
                    data-split-id="fixture"
                  >
                    <FixtureComposer
                      command={props.command}
                      state={state}
                      actions={actions}
                      editor={
                        props.command?.editor !== undefined ? (
                          props.command.editor
                        ) : (
                          <DraftEditor
                            config={buildConfig('chat')
                              .withHistory()
                              .withLinks({
                                floatingMenu: true,
                                autoLinkMatchMode: 'common-tlds',
                              })
                              .withFloatingFormatMenu()}
                            text={state.draft().text}
                            disabled={state.sending()}
                            initialSelection={props.command?.selection}
                            registerEscape={props.command?.registerEscape}
                            onChange={onDraftEdit}
                            onSubmit={() =>
                              fireAndForget(state.submit(), 'universal-input')
                            }
                            registerFocus={(callback) => {
                              focus = callback;
                            }}
                          />
                        )
                      }
                      taskFields={
                        params.has('task-references') ? (
                          <TaskReferenceFixture
                            state={state}
                            onValues={(values) => setTaskValues(() => values)}
                          />
                        ) : (
                          <span>Task properties</span>
                        )
                      }
                    />
                    <Show when={!props.embedded}>
                      <output data-testid="global-search-requests">
                        {JSON.stringify(globalSearchRequests())}
                      </output>
                      <output data-testid="search-queries">
                        {JSON.stringify(searchQueries())}
                      </output>
                      <output data-testid="opened-search-result">
                        {JSON.stringify(openedSearchResult())}
                      </output>
                      <output data-testid="agent-action">
                        {agentAction()}
                      </output>
                      <output data-testid="submission-count">
                        {sent().length}
                      </output>
                      <output data-testid="email-draft-count">
                        {savedEmailDrafts().length}
                      </output>
                      <pre data-testid="last-email-draft">
                        {JSON.stringify(savedEmailDrafts().at(-1))}
                      </pre>
                      <output data-testid="classification-count">
                        {classifications()}
                      </output>
                      <output data-testid="extraction-count">
                        {extractions()}
                      </output>
                      <output data-testid="connection-count">
                        {connections()}
                      </output>
                      <pre data-testid="last-submission">
                        {JSON.stringify(sent().at(-1))}
                      </pre>
                    </Show>
                  </div>
                </Show>
              </main>
            </ChannelDirectoryProvider>
          </EmailLinksContextProvider>
        </QuickAccessContextProvider>
      </UserContextProvider>
    </QueryClientProvider>
  );
}
