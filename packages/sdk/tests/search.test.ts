import { afterEach, expect, test } from 'bun:test';
import type { TagSetResponse } from '../generated/properties/types.gen';
import { AgentSession } from '../src/entities/agent-sessions/agent-session';
import { CalendarEvent } from '../src/entities/calendar/event';
import { Message } from '../src/entities/channels/message';
import { Chat } from '../src/entities/chats/chat';
import { Document } from '../src/entities/documents/document';
import { EmailThread } from '../src/entities/email/thread';
import { User } from '../src/entities/users/user';
import { Macro } from '../src/macro';
import { setDefaultSearchLimit } from '../src/utils/concurrency';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});
const nil = '00000000-0000-0000-0000-000000000000';
const runtimeTimeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
const macro = () =>
  new Macro({
    token: 'test-token',
    hosts: {
      search: 'https://search.test',
      properties: 'https://properties.test',
      email: 'https://email.test',
    },
  });

function serve(handler: (request: Request) => Response | Promise<Response>) {
  globalThis.fetch = (async (input) =>
    handler(
      input instanceof Request ? input : new Request(input),
    )) as typeof fetch;
}

const tagSets = [
  {
    scope: 'user',
    definition: { id: 'personal-def' },
    options: [
      { id: 'personal-option', value: { type: 'string', value: 'Launch' } },
    ],
  },
] as TagSetResponse[];

const tagProperty = (option: string) => ({
  definition: { data_type: 'TAG' },
  value: { type: 'SelectOption', value: [option] },
});

test('searches every type in one call and returns a typed handle per hit', async () => {
  const requests: { url: URL; body: unknown }[] = [];
  serve(async (request) => {
    const url = new URL(request.url);
    requests.push({ url, body: await request.json() });
    expect(url.pathname).toBe('/search');
    expect(request.headers.get('authorization')).toBe('Bearer test-token');
    if (url.searchParams.get('cursor') === 'next')
      return Response.json({
        results: [
          {
            type: 'chat',
            chat_id: 'chat',
            id: 'chat',
            name: 'Plan chat',
          },
        ],
      });
    return Response.json({
      results: [
        { type: 'document', document_id: 'doc', id: 'doc', name: 'Plan' },
        { type: 'email', thread_id: 'thread', id: 'thread' },
        {
          type: 'channelMessage',
          channel_id: 'channel',
          message_id: 'message',
          id: 'message',
        },
        {
          type: 'calendarEvent',
          id: 'event',
          name: 'Planning',
          calendar_event_search_results: [],
        },
        { type: 'agentSession', id: 'session', name: 'Plan session' },
      ],
      next_cursor: 'next',
    });
  });

  const results = [];
  for await (const result of macro().search.all('plan')) results.push(result);

  expect(requests.map(({ url }) => url.search)).toEqual([
    '?page_size=50',
    '?page_size=50&cursor=next',
  ]);
  expect(requests[0]?.body).toEqual({
    query: 'plan',
    match_type: 'partial',
    search_on: 'name_content',
    filters: { agent_session_filters: { include: true } },
    time_zone: runtimeTimeZone,
  });
  expect(results.map((result) => result.type)).toEqual([
    'document',
    'email',
    'channel_message',
    'calendar_event',
    'agent_session',
    'chat',
  ]);
  const [document, email, message, event, session, chat] = results;
  expect(document?.entity).toBeInstanceOf(Document);
  expect(document?.entity.id).toBe('doc');
  expect(email?.entity).toBeInstanceOf(EmailThread);
  expect(message?.entity).toBeInstanceOf(Message);
  if (message?.type !== 'channel_message') throw new Error('expected message');
  expect(message.entity.channelId).toBe('channel');
  expect(message.channel.id).toBe('channel');
  expect(event?.entity).toBeInstanceOf(CalendarEvent);
  if (event?.type !== 'calendar_event') throw new Error('expected event');
  expect(event.hit.name).toBe('Planning');
  expect(session?.entity).toBeInstanceOf(AgentSession);
  expect(chat?.entity).toBeInstanceOf(Chat);
  expect(chat?.tags).toEqual([]);
});

test('scopes to types, exact matching, an inbox and tags, and labels hit tags', async () => {
  const paths: string[] = [];
  serve(async (request) => {
    const url = new URL(request.url);
    paths.push(url.pathname);
    if (url.hostname === 'properties.test') return Response.json(tagSets);
    if (url.pathname.endsWith('/links'))
      return Response.json({
        links: [{ id: 'work-link', email_address: 'Me@Example.com' }],
      });
    expect(url.search).toBe('?page_size=10');
    expect(await request.json()).toEqual({
      query: '"launch plan"',
      match_type: 'exact',
      search_on: 'content',
      filters: {
        agent_session_filters: { ids: [nil] },
        chat_filters: { chat_ids: [nil] },
        channel_filters: { channel_ids: [nil] },
        project_filters: { project_ids: [nil] },
        call_filters: { channel_ids: [nil] },
        calendar_event_filters: { calendar_event_ids: [nil] },
        email_filters: { link_ids: ['work-link'] },
        tag_option_ids: ['personal-option'],
        tag_filter_mode: 'all',
      },
      calendar_event_scope: 'shared_with_you',
      time_zone: runtimeTimeZone,
    });
    return Response.json({
      results: [
        {
          type: 'document',
          document_id: 'doc',
          id: 'doc',
          properties: [tagProperty('personal-option'), tagProperty('other')],
        },
      ],
    });
  });

  const page = await macro().search.page('"launch plan"', {
    types: ['document', 'email'],
    searchOn: 'content',
    matchType: 'exact',
    inbox: ' me@example.com ',
    tags: [{ label: ' launch ' }],
    tagsMatch: 'all',
    calendarScope: 'shared_with_you',
    pageSize: 10,
  });

  expect(page.hasMore).toBe(false);
  expect(page.results[0]?.tags).toEqual([
    { label: 'Launch', scope: 'personal' },
  ]);
  // Tag sets are read once for both the filter and the labels.
  expect(paths.filter((path) => path === '/properties/tags')).toHaveLength(1);
});

test('agent session scope searches only those transcripts', async () => {
  serve(async (request) => {
    expect(await request.json()).toMatchObject({
      filters: {
        agent_session_filters: { include: true, ids: ['session'] },
        document_filters: { document_ids: [nil] },
        email_filters: { email_thread_ids: [nil] },
        chat_filters: { chat_ids: [nil] },
      },
    });
    return Response.json({ results: [] });
  });
  const client = macro();
  await client.search.page('deploy', {
    agentSessions: [client.agentSessions.byId('session')],
    types: ['document'],
  });
});

test("typed dates are read in the asked-for time zone, else the runtime's", async () => {
  const zones: unknown[] = [];
  serve(async (request) => {
    zones.push(((await request.json()) as { time_zone?: string }).time_zone);
    return Response.json({ results: [] });
  });
  const client = macro();
  await client.search.page('after:2025/01/31 lunch', {
    timeZone: 'America/New_York',
  });
  await client.search.page('after:2025/01/31 lunch');
  for await (const _ of client.email.search('after:2025/01/31 lunch')) break;

  expect(zones).toEqual(['America/New_York', runtimeTimeZone, runtimeTimeZone]);
});

test('companies are searched only when asked for', async () => {
  serve(async (request) => {
    expect(await request.json()).toMatchObject({ include_crm: true });
    return Response.json({
      results: [{ type: 'company', id: 'acme', name: 'Acme' }],
    });
  });
  const page = await macro().search.page('acme', { types: ['company'] });
  expect(page.results[0]?.type).toBe('company');
  expect(page.results[0]?.entity.id).toBe('acme');
});

test('rejects a bad page size, an unknown filter, an unknown type and an unknown tag before searching', async () => {
  let searches = 0;
  serve((request) => {
    if (new URL(request.url).hostname === 'properties.test')
      return Response.json(tagSets);
    searches++;
    return Response.json({ results: [] });
  });
  await expect(macro().search.page('plan', { pageSize: 101 })).rejects.toThrow(
    'Invalid search pageSize: 101',
  );
  await expect(
    // @ts-expect-error an unknown channel filter
    macro().search.page('plan', { channels: { sender: [] } }),
  ).rejects.toThrow('Invalid search channels.sender');
  await expect(
    macro().search.page('plan', { channels: { since: 'yesterday' } }),
  ).rejects.toThrow('Invalid search channels.since');
  await expect(
    macro().search.page('plan', { channels: { senders: [] } }),
  ).rejects.toThrow('Invalid search channels.senders: an empty list');
  await expect(
    // @ts-expect-error an unsupported type
    macro().search.page('plan', { types: ['spreadsheet'] }),
  ).rejects.toThrow('Invalid search types');
  await expect(
    macro().search.page('plan', { tags: [{ label: 'Missing' }] }),
  ).rejects.toThrow('Unknown tag "Missing". Available tags: Launch (personal)');
  expect(searches).toBe(0);
});

/** Serves searches, holding each until the test answers it. */
function heldSearches(count: number) {
  const seen = { inFlight: 0, most: 0, arrived: [] as string[] };
  const arrivals = Array.from({ length: count }, () =>
    Promise.withResolvers<void>(),
  );
  const answers = Array.from({ length: count }, () =>
    Promise.withResolvers<void>(),
  );
  serve(async (request) => {
    const { query } = (await request.json()) as { query: string };
    const index = seen.arrived.length;
    seen.arrived.push(query);
    seen.inFlight++;
    seen.most = Math.max(seen.most, seen.inFlight);
    arrivals[index]?.resolve();
    await answers[index]?.promise;
    seen.inFlight--;
    return Response.json({ results: [] });
  });
  return { seen, arrivals, answers };
}

test("a process search limit holds every client's searches together", async () => {
  setDefaultSearchLimit(2);
  try {
    const { seen, arrivals, answers } = heldSearches(3);
    const first = macro();
    const second = macro();
    const searches = [
      first.search.page('first'),
      Array.fromAsync(second.documents.search('second')),
      second.search.page('third'),
    ];
    await Promise.all([arrivals[0]?.promise, arrivals[1]?.promise]);
    answers[0]?.resolve();
    await arrivals[2]?.promise;
    answers[1]?.resolve();
    answers[2]?.resolve();
    await Promise.all(searches);

    expect([...seen.arrived].sort()).toEqual(['first', 'second', 'third']);
    expect(seen.most).toBe(2);
  } finally {
    setDefaultSearchLimit(undefined);
  }
});

test('without a process search limit a client sends its searches at once', async () => {
  const { seen, arrivals, answers } = heldSearches(3);
  const client = macro();
  const searches = [
    client.search.page('first'),
    client.search.page('second'),
    client.search.page('third'),
  ];
  await Promise.all(arrivals.map((arrival) => arrival.promise));
  for (const answer of answers) answer.resolve();
  await Promise.all(searches);

  expect(seen.most).toBe(3);
});

test('yields an item whose matches continue on the next page once, with every match', async () => {
  const message = (id: string) => ({
    message_id: id,
    highlight: { content: [`plan in ${id}`] },
  });
  serve((request) => {
    const url = new URL(request.url);
    if (url.searchParams.get('cursor') === 'next')
      return Response.json({
        results: [
          {
            type: 'email',
            thread_id: 'thread',
            id: 'thread',
            // m2 again: a match both pages carry counts once.
            email_message_search_results: [message('m2'), message('m3')],
          },
          {
            type: 'chat',
            chat_id: 'chat',
            id: 'chat',
            name: 'Plan chat',
            chat_search_results: [{ highlight: { content: ['the plan'] } }],
          },
          {
            type: 'document',
            document_id: 'doc',
            id: 'doc',
            name: 'Plan',
            document_search_results: [],
          },
        ],
      });
    return Response.json({
      results: [
        {
          type: 'email',
          thread_id: 'thread',
          id: 'thread',
          email_message_search_results: [message('m1'), message('m2')],
        },
        {
          type: 'chat',
          chat_id: 'chat',
          id: 'chat',
          name: 'Plan chat',
          chat_search_results: [{ highlight: { name: 'Plan chat' } }],
        },
      ],
      next_cursor: 'next',
    });
  });

  const results = [];
  for await (const result of macro().search.all('plan')) results.push(result);
  expect(results.map((result) => `${result.type}:${result.entity.id}`)).toEqual(
    ['email:thread', 'chat:chat', 'document:doc'],
  );
  const [email, chat] = results;
  if (email?.type !== 'email') throw new Error('expected email');
  expect(
    email.hit.email_message_search_results.map((hit) => hit.message_id),
  ).toEqual(['m1', 'm2', 'm3']);
  if (chat?.type !== 'chat') throw new Error('expected chat');
  expect(chat.hit.chat_search_results).toHaveLength(2);

  // The repeated items don't count toward maxItems.
  const capped = [];
  for await (const result of macro().search.all('plan', { maxItems: 3 }))
    capped.push(result);
  expect(capped.map((result) => `${result.type}:${result.entity.id}`)).toEqual([
    'email:thread',
    'chat:chat',
    'document:doc',
  ]);
});

test('channel message filters search by sender, mention and date alone, and seed each hit', async () => {
  const requests: { url: URL; body: unknown }[] = [];
  serve(async (request) => {
    const url = new URL(request.url);
    requests.push({ url, body: await request.json() });
    return Response.json({
      results: [
        {
          type: 'channelMessage',
          id: 'channel',
          channel_id: 'channel',
          channel_type: 'public',
          channel_name: 'launch',
          message_id: 'message',
          thread_id: 'root',
          sender_id: 'macro|me@example.com',
          mentioned_user_ids: ['macro|ada@example.com'],
          created_at: '2026-01-15T10:00:00Z',
          updated_at: '2026-01-15T10:05:00Z',
          highlight: { content: ['ship it @ada'] },
        },
      ],
    });
  });
  const client = macro();
  const me = User.byId(client._client, 'macro|me@example.com');
  const ada = User.byId(client._client, 'macro|ada@example.com');

  const page = await client.search.page('', {
    types: ['channel'],
    pageSize: 100,
    channels: {
      senders: [me],
      mentions: [ada],
      since: new Date('2026-01-15T05:00:00Z'),
    },
  });

  expect(requests[0]?.url.search).toBe('?page_size=100');
  const body = requests[0]?.body as {
    query: string;
    filters: { channel_filters: unknown };
  };
  expect(body.query).toBe('');
  expect(body.filters.channel_filters).toEqual({
    sender_ids: ['macro|me@example.com'],
    mentions: ['macro|ada@example.com'],
    created_after: '2026-01-15T05:00:00.000Z',
  });
  const [result] = page.results;
  if (result?.type !== 'channel_message') throw new Error('expected message');
  expect('type' in result.hit).toBe(false);
  expect(result.sender.id).toBe('macro|me@example.com');
  expect(result.mentions.map((user) => user.id)).toEqual([
    'macro|ada@example.com',
  ]);
  // Every field the hit holds reads without another request.
  expect(await result.entity.createdAt()).toBe('2026-01-15T10:00:00Z');
  expect(await result.entity.updatedAt()).toBe('2026-01-15T10:05:00Z');
  expect((await result.entity.author()).id).toBe('macro|me@example.com');
  expect(await result.channel.type()).toBe('public');
  expect(await result.channel.name()).toBe('launch');
  expect(requests).toHaveLength(1);
});

test('per-kind filters narrow their own kind beside the types left out', async () => {
  let body: { filters: Record<string, unknown> } | undefined;
  serve(async (request) => {
    body = (await request.json()) as typeof body;
    return Response.json({ results: [] });
  });
  const client = macro();
  const ada = User.byId(client._client, 'macro|ada@example.com');

  await client.search.page('roadmap', {
    types: ['document', 'call'],
    documents: { owners: [ada] },
    calls: { speakers: [ada], status: 'attended' },
    channels: { senders: [ada] },
  });

  expect(body?.filters.document_filters).toEqual({
    owners: ['macro|ada@example.com'],
  });
  expect(body?.filters.call_filters).toEqual({
    speaker_ids: ['macro|ada@example.com'],
    status: 'ATTENDED',
  });
  // Channels are left out, so their filter gives way to the exclusion.
  expect(body?.filters.channel_filters).toEqual({ channel_ids: [nil] });
});
