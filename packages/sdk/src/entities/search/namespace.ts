import { match } from 'ts-pattern';
import type {
  EntityFilters,
  UnifiedSearchRequest,
  UnifiedSearchResponseItem,
} from '../../../generated/search/types.gen';
import { type IterationOptions, iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { AgentSession } from '../agent-sessions/agent-session';
import { CalendarEvent } from '../calendar/event';
import { CallRecord } from '../calls/call-record';
import { Channel } from '../channels/channel';
import { Message } from '../channels/message';
import { Chat } from '../chats/chat';
import { Company } from '../crm/company';
import { Document } from '../documents/document';
import { EmailThread } from '../email/thread';
import { Project } from '../projects/project';
import { User } from '../users/user';
import { visibleTags } from '../workspace/items';
import { WorkspaceQuery } from '../workspace/query';
import type { WorkspaceTag } from '../workspace/types';
import { exclusions } from './exclusions';
import { validateKindFilters, withKindFilters } from './filters';
import { searchTimeZone } from './options';
import type {
  SearchOptions,
  SearchPage,
  SearchPageOptions,
  SearchResult,
  SearchType,
} from './types';

const DEFAULT_PAGE_SIZE = 50;

/** The server's largest page. */
const MAX_PAGE_SIZE = 100;

const searchTypes: readonly SearchType[] = [
  ...(Object.keys(exclusions) as SearchType[]),
  'company',
];

/**
 * Search the user's Macro content across every kind of item in one call:
 * documents and tasks, email, channels and their messages, projects, call
 * transcripts, calendar events, agent session transcripts, AI chats, and CRM
 * companies when asked for. Results come newest first by last update, as
 * typed entity handles, with the same filters as the per-type searches and
 * more: exact matching, tags, one inbox, agent session transcripts, and
 * per-kind filters such as a channel message's sender, mentions and date.
 *
 * @routing Use when finding or looking up the user's own Macro content by keyword, across types or in one; not browsing recent items (`macro.workspace`), the web, or one item already in context.
 *
 * @agent
 * Search is keyword search, not semantic: pass 1-3 words that would literally appear in the item, not the user's description. Whitespace-separated terms are ANDed; for documents and email each word is a prefix and terms may match different passages, while for other kinds the query is one adjacent phrase prefix, so long phrases match nothing. Quote a multi-word phrase; use matchType 'exact' for a whole word, identifier or email address. Search a person and a topic separately. To find someone's email, search their quoted address, not their name.
 *
 * Every search reads operators in the query that choose kinds and narrow them, ANDed with its words: type:doc|task|email|channel|call|folder|agent|calendar (or their plurals, documents and mail) or a file type that narrows to documents of it, type:pdf|md|docx|canvas|spreadsheet|code|image|video|snippet|skill|other, status:not_started|in_progress|in_review|completed|canceled for tasks (or the shown name in quotes, status:"in progress", and done, todo, open) or missed|attended|unattended for calls, priority:low|medium|high|urgent, assignee: and author: (who created a task) with me, an address, or a name (any of the people in the user's contacts and team whose name it names by word starts, up to 20: assignee:ana, assignee:"ana lima"; a name naming nobody matches nothing), tag:<name>, inbox:<address>, in:#<channel>, in:<name> (the channel called that and mail with that label, each by its own; in:inbox and Mail's other views stay views), and from:me, an address or a name: who sent it, so the channel messages that person posted, the call segments they spoke and the mail from them, from:me being mail from any of the user's own inboxes and a name matching mail by the sender's name, as Mail's from:ana does. Kinds with no sender drop out, and beside in:#<channel> from: keeps to that channel. OR (in any case) between two of the same operator joins them (tag:a OR tag:b); repeated without it, each must hold (tag:a OR tag:b tag:c finds items tagged c and either a or b), except type:, status: and priority:, whose repeated values are alternatives (type:task type:doc). Quote a value with a space (tag:"team offsite"): unquoted, tag:team offsite reads tag:team and the word offsite. from:a OR from:b finds messages, calls and events by either, and mail from either when each is me or an address, beside type:email in the query too (types: ['email'] alone reads it as Mail's own search does, each sender required), but no mail when a name is among them; two from: beside type:call, a file type beside type:task, snippet or skill without type:doc (which keeps every document), and more than 5 distinct names across from:, assignee: and author: are refused with a 400. A minus before a word or quoted phrase (-draft, -"team lunch") leaves out every result that word would match, of every kind; one inside a word (e-mail) is part of it. A query of operators or minus words alone runs for email (in:<name> alone searches the mail it reaches), and from: alone also lists the sender's channel messages and the call segments they spoke, newest first; any other is refused with a 400: give it a word, or list tasks by status or assignee with macro.workspace.
 *
 * Email search reads Gmail's operators in the query, ANDed with its words: subject:word or subject:"a phrase", from: (from:me: from any of the user's own inboxes), to: (To, Cc and Bcc), cc:, bcc:, in:inbox|signal|noise|archived|sent|drafts|calendar|shared|favorites (in:trash and in:spam find nothing: the search index never holds those folders), in:<tag or label> and label:<tag or label>, is:unread|read|starred|shared, has:attachment (or has:attachments), after:2025/01/31 and before: (a day, from its midnight in timeZone), newer_than:/older_than: with 3d, 2w, 1m or 1y, and a minus before any of them to leave matching mail out (-in:inbox, -from:ana). A query with one of these operators returns email only, except from: and in:<name>, which reach channels and calls too as above. In code mode pass the user's timeZone when the query has dates.
 *
 * Results come newest first by last update (an edited message sorts by its edit), never by relevance; pageSize is at most 100. Each result's type is snake_case (document, email, channel, channel_message, project, call, calendar_event, agent_session, chat, company). r.hit holds the item's metadata (names, times, sender, highlights); r.entity is a handle whose fields the hit already holds read without a request, while any other read fetches the item, one request each. Filter and sort on r.hit, then read r.entity only for the few results you keep.
 *
 * Narrow one kind with its filter, ANDed with the words: channels {senders, mentions, threads, channels, channelTypes, since, until} for channel messages, documents {owners, projects}, calls {speakers, channels, status}, calendarEvents {attendees, organizers}. Each narrows only its own kind, so pass types too. A channel message filter needs no word: macro.search.page('', {types: ['channel'], channels: {...}}) lists the messages it admits, newest first. To find messages by sender, mention or date, search with these filters; never scan channels and read each thread.
 *
 * Use macro.search.all(query) when the request does not name one kind of item, and keep any scope the user gives (types, inbox, tags) on follow-ups and retries. Per-type searches remain for one kind: macro.documents.search returns document handles, macro.email.search email threads, macro.tasks.search tasks. SearchOpts and SearchOptions select searchOn: 'name', 'content', or 'name_content'. These iterators auto-paginate; bound the work explicitly and record when you stop before exhaustion.
 *
 * Every search, this one and every entity's, is a heavy request that often takes seconds; code mode sends at most four at once and queues the rest in call order. Search less rather than one at a time: search several kinds with one macro.search.all(query), passing types only for kinds the user named, rather than one per-type search each, don't split one question into near-duplicate queries, and run the independent searches that remain together with Promise.all or Promise.allSettled.
 *
 * For activity rather than keywords ("what happened today", "catch me up", my recent or favorite items, tasks updated this week), browse with macro.workspace.page or macro.workspace.list, filtered by type, time, tags or inbox; for a sample of several kinds, fetch one small page per type concurrently. Read an AI chat's messages with macro.chats.byId(id).history(), or chat.history() on a search or workspace result.
 *
 * ```typescript
 * export async function main({macro}: CodeContext) {
 *   const queries = ['launch decision', 'release readiness'];
 *   const outcomes = await Promise.all(queries.map(async query => {
 *     const evidence = [];
 *     let stoppedEarly = false;
 *     try {
 *       for await (const result of macro.search.all(query, {searchOn:'content'})) {
 *         if (evidence.length === 5) { stoppedEarly = true; break; }
 *         evidence.push({type:result.type, id:result.entity.id, name:'name' in result.hit ? result.hit.name : undefined,
 *           text: result.type === 'document' ? (await result.entity.content()).slice(0,3000) : undefined});
 *       }
 *       return {query,evidence,stoppedEarly};
 *     } catch (error) {
 *       return {query,evidence,error:String(error)};
 *     }
 *   }));
 *   return {data: outcomes, reviews:[]};
 * }
 * ```
 * Preserve useful evidence from each query. A short sample cannot establish corpus-wide completeness or absence. Use precise terms, metadata and relevant reads before expanding breadth. Do not swallow a failed query; record its error with the evidence gathered so far. Normal for/while/for-await with break and sequential dependent calls are supported.
 *
 * Skills are instructions to follow. When a request names a skill that is not attached, find it by name with macro.documents.skills({query}), which includes built-in skills, read its instructions with skill.content() before doing the task, and follow them for that request only.
 *
 * @example Messages sent today that @-mention a teammate, newest first
 * ```typescript
 * export async function main({macro}: CodeContext) {
 *   const [me, people] = await Promise.all([macro.users.me(), macro.users.search('ada@example.com')]);
 *   const ada = people[0];
 *   if (!ada) return {data: 'No such person in your contacts.'};
 *   const page = await macro.search.page('', {
 *     types: ['channel'], pageSize: 100,
 *     channels: {senders: [me], mentions: [ada], since: '2026-01-15T05:00:00Z'},
 *   });
 *   const messages = [];
 *   for (const r of page.results) {
 *     if (r.type !== 'channel_message') continue;
 *     messages.push({channel: r.hit.channel_name, at: r.hit.created_at,
 *       text: r.hit.highlight.content?.[0], url: r.entity.webUrl()});
 *   }
 *   return {data: messages, hasMore: page.hasMore};
 * }
 * ```
 *
 * @example Find a contract across email and documents, in one inbox
 * ```typescript
 * const page = await macro.search.page('"master services agreement"', {
 *   types: ['email', 'document'], inbox: 'me@example.com', matchType: 'exact',
 * });
 * return {data: page.results.map(r => ({type: r.type, id: r.entity.id, tags: r.tags})),
 *   hasMore: page.hasMore};
 * ```
 */
export class SearchNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * One bounded page of matches across every kind of item, newest first by
   * last update; resume with `nextCursor` and the same options. An empty query
   * searches by filters alone, which runs only for channel messages narrowed by
   * `channels` and for email narrowed by an operator or filter. A query with an
   * email operator (`subject:`, `in:sent`, `is:unread`, `after:2025/01/31`)
   * returns email only; in code mode pass the user's
   * `timeZone` when it has dates.
   *
   * @readonly
   */
  async page(
    query: string,
    options: SearchPageOptions = {},
  ): Promise<SearchPage> {
    const scope = new WorkspaceQuery(this.client);
    return this.fetch(
      scope,
      await this.request(scope, query, options),
      options,
      options.cursor,
    );
  }

  /**
   * Every match across every kind of item, newest first by last update, auto-paginated; `maxItems` caps the total.
   * Break a `for await` loop to stop; no further page is fetched. Each item
   * comes once: when a later page brings more matching passages for one
   * already yielded (a thread's messages, a chat's name and content), they
   * are added to its `hit`. A query
   * with an email operator (`subject:`, `in:sent`, `is:unread`,
   * `after:2025/01/31`) returns email only; in code mode pass the user's
   * `timeZone` when it has dates.
   *
   * @readonly
   */
  all(
    query: string,
    options: SearchOptions & IterationOptions = {},
  ): AsyncGenerator<SearchResult> {
    const { maxItems: _maxItems, ...search } = options;
    return iterate(
      'search.all',
      options,
      {
        types: true,
        searchOn: true,
        matchType: true,
        tags: true,
        tagsMatch: true,
        inbox: true,
        agentSessions: true,
        calendarScope: true,
        pageSize: true,
        timeZone: true,
        channels: true,
        documents: true,
        calls: true,
        calendarEvents: true,
      },
      () => this.allPages(query, search),
    );
  }

  private async *allPages(
    query: string,
    options: SearchOptions,
  ): AsyncGenerator<SearchResult> {
    const scope = new WorkspaceQuery(this.client);
    const body = await this.request(scope, query, options);
    // A page ends where its result budget runs out, so an item whose matches
    // fall on both sides of that point comes back on the next page.
    const yielded = new Map<string, SearchResult>();
    yield* paginate(async (cursor) => {
      const page = await this.fetch(scope, body, options, cursor);
      const items = page.results.filter((result) => {
        const key = `${result.type}:${result.entity.id}`;
        const earlier = yielded.get(key);
        if (earlier) addMatches(earlier, result);
        else yielded.set(key, result);
        return !earlier;
      });
      return { items, nextCursor: page.nextCursor };
    });
  }

  private async request(
    scope: WorkspaceQuery,
    query: string,
    options: SearchOptions,
  ): Promise<UnifiedSearchRequest> {
    validate(query, options);
    const [link, tags] = await Promise.all([
      scope.inbox(options.inbox),
      scope.tags(options.tags, options.tagsMatch),
    ]);
    let filters: EntityFilters = withKindFilters(
      link ? { email_filters: { link_ids: [link.id] } } : {},
      options,
    );
    filters = {
      ...filters,
      ...(tags.length
        ? {
            tag_option_ids: tags.map((tag) => tag.id),
            tag_filter_mode: options.tagsMatch ?? 'any',
          }
        : {}),
    };
    // Named sessions alone, whatever the types; otherwise the requested types.
    const sessions = options.agentSessions ?? [];
    const types: readonly SearchType[] = sessions.length
      ? ['agent_session']
      : (options.types ?? []);
    if (!types.length) {
      filters.agent_session_filters = { include: true };
    } else {
      for (const [type, exclude] of Object.entries(exclusions))
        if (!types.includes(type as SearchType)) filters = exclude(filters);
      if (types.includes('agent_session'))
        filters.agent_session_filters = {
          include: true,
          ...(sessions.length
            ? { ids: sessions.map((session) => session.id) }
            : {}),
        };
    }
    const timeZone = searchTimeZone(options.timeZone);
    return {
      query,
      match_type: options.matchType ?? 'partial',
      search_on: options.searchOn ?? 'name_content',
      filters,
      ...(timeZone ? { time_zone: timeZone } : {}),
      ...(types.includes('company') ? { include_crm: true } : {}),
      ...(options.calendarScope
        ? { calendar_event_scope: options.calendarScope }
        : {}),
    };
  }

  private async fetch(
    scope: WorkspaceQuery,
    body: UnifiedSearchRequest,
    options: SearchOptions,
    cursor?: string,
  ): Promise<SearchPage> {
    const { results, next_cursor } = unwrap(
      await this.client.search.unifiedSearch({
        body,
        query: {
          page_size: options.pageSize ?? DEFAULT_PAGE_SIZE,
          ...(cursor ? { cursor } : {}),
        },
      }),
    );
    const tagged = results.some((hit) =>
      propertiesOf(hit).some(
        (property) => property.definition.data_type === 'TAG',
      ),
    );
    const tagMap = tagged ? await scope.tagMap() : new Map();
    return {
      results: results.map((hit) => searchResult(this.client, hit, tagMap)),
      nextCursor: next_cursor,
      hasMore: next_cursor != null,
    };
  }
}

/** `earlier`'s matches with those of `later` it doesn't already hold. */
function joined<T>(earlier: T[], later: T[]): T[] {
  const held = new Set(earlier.map((match) => JSON.stringify(match)));
  return [
    ...earlier,
    ...later.filter((match) => !held.has(JSON.stringify(match))),
  ];
}

/**
 * Adds the matching passages a later page brings for an item to its hit
 * from an earlier page, as one page lists every match of an item.
 */
function addMatches(earlier: SearchResult, later: SearchResult): void {
  match([earlier, later])
    .with([{ type: 'document' }, { type: 'document' }], ([into, from]) => {
      into.hit.document_search_results = joined(
        into.hit.document_search_results,
        from.hit.document_search_results,
      );
    })
    .with([{ type: 'email' }, { type: 'email' }], ([into, from]) => {
      into.hit.email_message_search_results = joined(
        into.hit.email_message_search_results,
        from.hit.email_message_search_results,
      );
    })
    .with([{ type: 'chat' }, { type: 'chat' }], ([into, from]) => {
      into.hit.chat_search_results = joined(
        into.hit.chat_search_results,
        from.hit.chat_search_results,
      );
    })
    .with([{ type: 'project' }, { type: 'project' }], ([into, from]) => {
      into.hit.project_search_results = joined(
        into.hit.project_search_results,
        from.hit.project_search_results,
      );
    })
    .with(
      [{ type: 'calendar_event' }, { type: 'calendar_event' }],
      ([into, from]) => {
        into.hit.calendar_event_search_results = joined(
          into.hit.calendar_event_search_results,
          from.hit.calendar_event_search_results,
        );
      },
    )
    .with([{ type: 'call' }, { type: 'call' }], ([into, from]) => {
      into.hit.call_search_results = joined(
        into.hit.call_search_results,
        from.hit.call_search_results,
      );
    })
    .with(
      [{ type: 'agent_session' }, { type: 'agent_session' }],
      ([into, from]) => {
        into.hit.agent_session_search_results = joined(
          into.hit.agent_session_search_results,
          from.hit.agent_session_search_results,
        );
      },
    )
    // A channel's or company's name hit and a message's single hit have no
    // passages to add.
    .otherwise(() => undefined);
}

/** Fail on a JavaScript caller's typo before it silently broadens the search. */
function validate(query: string, options: SearchOptions) {
  if (typeof query !== 'string')
    throw new Error(
      'Search query must be a string; pass an empty one to search by filters alone.',
    );
  if (
    options.pageSize !== undefined &&
    !(
      Number.isInteger(options.pageSize) &&
      options.pageSize >= 1 &&
      options.pageSize <= MAX_PAGE_SIZE
    )
  )
    throw new Error(
      `Invalid search pageSize: ${options.pageSize}. Use a whole number from 1 to ${MAX_PAGE_SIZE}.`,
    );
  validateKindFilters(options);
  if (
    options.types !== undefined &&
    (!Array.isArray(options.types) ||
      options.types.some((type) => !searchTypes.includes(type)))
  )
    throw new Error(
      `Invalid search types. Supported values: ${searchTypes.join(', ')}. Tasks are documents.`,
    );
  if (options.timeZone !== undefined && typeof options.timeZone !== 'string')
    throw new Error(`Invalid search timeZone: ${options.timeZone}`);
  for (const [name, value, allowed] of [
    ['searchOn', options.searchOn, ['name', 'content', 'name_content']],
    ['matchType', options.matchType, ['partial', 'exact']],
    ['tagsMatch', options.tagsMatch, ['any', 'all']],
    ['calendarScope', options.calendarScope, ['own', 'shared_with_you']],
  ] as const) {
    if (value !== undefined && !(allowed as readonly string[]).includes(value))
      throw new Error(`Invalid search ${name}: ${value}`);
  }
}

function propertiesOf(hit: UnifiedSearchResponseItem) {
  return ('properties' in hit ? hit.properties : undefined) ?? [];
}

function searchResult(
  client: MacroClient,
  wire: UnifiedSearchResponseItem,
  tagMap: Map<string, WorkspaceTag>,
): SearchResult {
  const tags = visibleTags(propertiesOf(wire), tagMap);
  return match(wire)
    .returnType<SearchResult>()
    .with({ type: 'document' }, ({ type: _, ...hit }) => ({
      type: 'document',
      entity: Document.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'email' }, ({ type: _, ...hit }) => ({
      type: 'email',
      entity: EmailThread.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'channel' }, ({ type: _, ...hit }) => ({
      type: 'channel',
      entity: Channel.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'channelMessage' }, ({ type: _, ...hit }) => ({
      type: 'channel_message',
      entity: Message.fromSearchHit(client, hit),
      channel: Channel.fromSearchHit(client, hit),
      sender: User.byId(client, hit.sender_id),
      mentions: (hit.mentioned_user_ids ?? []).map((id) =>
        User.byId(client, id),
      ),
      hit,
      tags,
    }))
    .with({ type: 'project' }, ({ type: _, ...hit }) => ({
      type: 'project',
      entity: Project.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'call' }, ({ type: _, ...hit }) => ({
      type: 'call',
      entity: CallRecord.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'calendarEvent' }, ({ type: _, ...hit }) => ({
      type: 'calendar_event',
      entity: CalendarEvent.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'agentSession' }, ({ type: _, ...hit }) => ({
      type: 'agent_session',
      entity: AgentSession.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'chat' }, ({ type: _, ...hit }) => ({
      type: 'chat',
      entity: Chat.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .with({ type: 'company' }, ({ type: _, ...hit }) => ({
      type: 'company',
      entity: Company.fromSearchHit(client, hit),
      hit,
      tags,
    }))
    .exhaustive();
}
