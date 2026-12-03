import type {
  CalendarEventSearchScope,
  UnifiedSearchResponseItem,
} from '../../../generated/search/types.gen';
import type { AgentSession } from '../agent-sessions/agent-session';
import type { CalendarEvent } from '../calendar/event';
import type { CallRecord } from '../calls/call-record';
import type { Channel } from '../channels/channel';
import type { Message } from '../channels/message';
import type { Chat } from '../chats/chat';
import type { Company } from '../crm/company';
import type { Document } from '../documents/document';
import type { EmailThread } from '../email/thread';
import type { Project } from '../projects/project';
import type { User } from '../users/user';
import type { TagFilter } from '../workspace/query';
import type { WorkspaceTag } from '../workspace/types';
import type { KindFilters } from './filters';
import type { SearchOn } from './options';

/**
 * The kinds of item one search can reach. `document` includes tasks;
 * `channel` covers channel names and the messages posted in them; `company`
 * is CRM, searched only when named.
 */
export type SearchType =
  | 'document'
  | 'email'
  | 'channel'
  | 'project'
  | 'call'
  | 'calendar_event'
  | 'agent_session'
  | 'chat'
  | 'company';

/**
 * Options shared by {@link SearchNamespace.page} and {@link SearchNamespace.all}.
 * `channels`, `documents`, `calls` and `calendarEvents` narrow their own kind
 * only and leave every other kind as it is; pass `types` to search that kind
 * alone.
 */
export type SearchOptions = KindFilters & {
  /**
   * Which kinds of item to search. Omit to search every kind but `company`;
   * set it only when the user scopes the request, and keep that scope on
   * follow-ups and retries.
   */
  types?: SearchType[];
  /** Match names, content or both (the default). Projects and calendar events have only names. */
  searchOn?: SearchOn;
  /**
   * `partial` (the default) matches each word as a prefix, so `scri` matches
   * `script`; `exact` matches whole tokens or a quoted phrase, for an exact
   * word, identifier or email address.
   */
  matchType?: 'partial' | 'exact';
  /**
   * Only items carrying these tags, by case-insensitive label; set `scope`
   * only when the user tells personal and team tags apart. An unknown label
   * fails with the available tags. Only documents, email, projects, calls and
   * calendar events carry tags.
   */
  tags?: TagFilter[];
  /** `any` (the default) or `all` of `tags`; `all` rejects a label both scopes share. */
  tagsMatch?: 'any' | 'all';
  /** Restrict email results to one connected inbox, by its address. Omit for every accessible inbox. */
  inbox?: string;
  /**
   * Search only these agent sessions' transcripts, and nothing else; `types`
   * is then ignored. Pass your own session to find the exact words of
   * something said earlier in it.
   */
  agentSessions?: AgentSession[];
  /**
   * `own` (the default): events on the caller's own and delegated calendars.
   * `shared_with_you`: only events shared to a channel they are in that are
   * on none of their calendars.
   */
  calendarScope?: CalendarEventSearchScope;
  /** Results per request, 1 to 100, default 50. Iteration may fetch many pages. */
  pageSize?: number;
  /**
   * The IANA time zone typed dates are read in, such as `America/New_York`:
   * `after:2017/06/01` starts at that day's midnight there. Defaults to this
   * runtime's zone; code mode runs in UTC, so pass the user's.
   */
  timeZone?: string;
};

/** Resume a page with its opaque cursor and the same options. */
export type SearchPageOptions = SearchOptions & { cursor?: string };

type Hit = UnifiedSearchResponseItem;

/** The search hit of one kind, without the wire's own `type`: the result's `type` names the kind. */
type HitOf<Kind extends Hit['type']> = Omit<
  Extract<Hit, { type: Kind }>,
  'type'
>;

/** A document or task hit: `document_name`, `file_type`, `owner_id`, matching passages and `metadata` (created, updated, project). */
export type DocumentHit = HitOf<'document'>;
/** An email thread hit: `subject`, `participants`, `snippet`, `is_read`, matching messages. */
export type EmailHit = HitOf<'email'>;
/** A channel matched by its name: `channel_type`, the name `highlight` and `metadata`. */
export type ChannelHit = HitOf<'channel'>;
/**
 * A channel message hit: `channel_name` (as the user sees it), `sender_id`,
 * `mentioned_user_ids`, `thread_id` (absent for a thread's root),
 * `created_at`, `updated_at`, `deleted_at` and `highlight.content`: the
 * matched passage, or the message's start when the search had no word.
 */
export type ChannelMessageHit = HitOf<'channelMessage'>;
/** A project hit: `name`, `created_at`, `updated_at` and `metadata`. */
export type ProjectHit = HitOf<'project'>;
/** A call transcript hit: `name`, `channel_id`, `participant_ids`, matching passages and `metadata` (start, end, status). */
export type CallHit = HitOf<'call'>;
/** A calendar event hit: `name` and `metadata` (time, status, organizer, role, calendar). */
export type CalendarEventHit = HitOf<'calendarEvent'>;
/** An agent session transcript hit: `name`, `created_at`, `updated_at` and matching messages. */
export type AgentSessionHit = HitOf<'agentSession'>;
/** An AI chat hit: `name` and matching messages. */
export type ChatHit = HitOf<'chat'>;
/** A CRM company hit: `name`, `domains`, `description`. */
export type CompanyHit = HitOf<'company'>;

type Entry<Type extends string, Entity, KindHit> = {
  /** The kind of item. */
  type: Type;
  /**
   * A handle to the matching item. The fields the hit already holds (names,
   * times, sender) read without a request; anything else loads on first
   * access, one request per item.
   */
  entity: Entity;
  /** The search hit: name, highlights, matching passages and metadata, readable without another request. */
  hit: KindHit;
  /** The caller-visible tags on the item. */
  tags: WorkspaceTag[];
};

export type DocumentResult = Entry<'document', Document, DocumentHit>;
export type EmailResult = Entry<'email', EmailThread, EmailHit>;
export type ChannelResult = Entry<'channel', Channel, ChannelHit>;
export type ChannelMessageResult = Entry<
  'channel_message',
  Message,
  ChannelMessageHit
> & {
  /** The channel the message was posted in. */
  channel: Channel;
  /** Who sent the message. */
  sender: User;
  /** The users the message @-mentions. */
  mentions: User[];
};
export type ProjectResult = Entry<'project', Project, ProjectHit>;
export type CallResult = Entry<'call', CallRecord, CallHit>;
export type CalendarEventResult = Entry<
  'calendar_event',
  CalendarEvent,
  CalendarEventHit
>;
export type AgentSessionResult = Entry<
  'agent_session',
  AgentSession,
  AgentSessionHit
>;
export type ChatResult = Entry<'chat', Chat, ChatHit>;
export type CompanyResult = Entry<'company', Company, CompanyHit>;

/** One match, discriminated by its snake_case `type`: a {@link SearchType}, or `channel_message` for a message in a channel. */
export type SearchResult =
  | DocumentResult
  | EmailResult
  | ChannelResult
  | ChannelMessageResult
  | ProjectResult
  | CallResult
  | CalendarEventResult
  | AgentSessionResult
  | ChatResult
  | CompanyResult;

/** A bounded page, newest first by last update. A cursor means more results exist, not an exact total count. */
export type SearchPage = {
  results: SearchResult[];
  nextCursor?: string | null;
  hasMore: boolean;
};
