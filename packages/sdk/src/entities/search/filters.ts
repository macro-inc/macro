/**
 * Per-kind search filters: what {@link SearchOptions} takes for one kind of
 * item, and how each becomes the unified search request's filters.
 *
 * @packageDocumentation
 */

import type { EntityFilters } from '../../../generated/search/types.gen';
import type { ChannelType } from '../../../generated/storage/types.gen';
import type { Channel } from '../channels/channel';
import type { Message } from '../channels/message';
import type { Project } from '../projects/project';
import type { User } from '../users/user';

/**
 * Narrows channel messages. Every filter given must hold. A search with only
 * these filters and no words lists the messages they admit, newest first,
 * when `types` is `['channel']` (or `['channel', 'email']` with an email
 * operator or filter). Channel names never match a search that sets
 * `senders`, `mentions`, `threads`, `since` or `until`, since a name says
 * nothing about them.
 */
export type ChannelMessageFilter = {
  /** Only messages sent by one of these users. */
  senders?: User[];
  /** Only messages that @-mention one of these users by name; `@here` and other group mentions don't count. */
  mentions?: User[];
  /** Only messages in these threads: each thread's root message, which matches it and every reply. */
  threads?: Message[];
  /** Only messages in these channels (of those the user is in). */
  channels?: Channel[];
  /** Only messages in channels of these types. */
  channelTypes?: ChannelType[];
  /**
   * Only messages sent at or after this instant. A date alone is UTC
   * midnight, so for "today" pass the user's local midnight as an instant.
   */
  since?: Date | string;
  /** Only messages sent before this instant. */
  until?: Date | string;
};

/** Narrows documents and tasks. Every filter given must hold. */
export type DocumentFilter = {
  /** Only documents one of these users owns. */
  owners?: User[];
  /** Only documents in one of these projects or their sub-projects. */
  projects?: Project[];
};

/** Narrows call transcripts. Every filter given must hold. */
export type CallFilter = {
  /** Only transcript passages one of these users spoke. */
  speakers?: User[];
  /** Only calls held in one of these channels. */
  channels?: Channel[];
  /** Only calls the user `attended`, `missed` (held in a channel they are in) or neither (`unattended`). */
  status?: 'attended' | 'missed' | 'unattended';
};

/** Narrows calendar events. Every filter given must hold. */
export type CalendarEventFilter = {
  /** Only events one of these addresses attends. */
  attendees?: string[];
  /** Only events one of these addresses organizes. */
  organizers?: string[];
};

/** The per-kind filters {@link SearchOptions} takes. */
export type KindFilters = {
  channels?: ChannelMessageFilter;
  documents?: DocumentFilter;
  calls?: CallFilter;
  calendarEvents?: CalendarEventFilter;
};

const callStatuses = {
  attended: 'ATTENDED',
  missed: 'MISSED',
  unattended: 'UNATTENDED',
} as const;

/** The allowed keys of each per-kind filter, so a typo fails instead of widening the search. */
const allowedKeys: { [Kind in keyof KindFilters]-?: readonly string[] } = {
  channels: [
    'senders',
    'mentions',
    'threads',
    'channels',
    'channelTypes',
    'since',
    'until',
  ],
  documents: ['owners', 'projects'],
  calls: ['speakers', 'channels', 'status'],
  calendarEvents: ['attendees', 'organizers'],
};

const ids = (handles: readonly { id: string }[] | undefined) =>
  handles?.length ? handles.map((handle) => handle.id) : undefined;

/** An instant as the API reads it, or a thrown error naming the option. */
function instant(
  name: string,
  value: Date | string | undefined,
): string | undefined {
  if (value === undefined) return undefined;
  const date = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(date.getTime()))
    throw new Error(
      `Invalid search ${name}: ${String(value)}. Pass a Date or an ISO 8601 instant.`,
    );
  return date.toISOString();
}

/** Throw on an unknown key or a non-array list in a per-kind filter. */
export function validateKindFilters(filters: KindFilters): void {
  for (const [kind, keys] of Object.entries(allowedKeys)) {
    const value = filters[kind as keyof KindFilters];
    if (value === undefined) continue;
    if (typeof value !== 'object' || value === null || Array.isArray(value))
      throw new Error(`Invalid search ${kind}: expected an object.`);
    for (const [key, field] of Object.entries(value)) {
      if (!keys.includes(key))
        throw new Error(
          `Invalid search ${kind}.${key}; ${kind} takes ${keys.join(', ')}.`,
        );
      const list = !['since', 'until', 'status'].includes(key);
      if (list && field !== undefined && !Array.isArray(field))
        throw new Error(`Invalid search ${kind}.${key}: expected an array.`);
      // An empty list would apply no filter and widen the search.
      if (list && Array.isArray(field) && field.length === 0)
        throw new Error(
          `Invalid search ${kind}.${key}: an empty list; leave it out to apply no filter.`,
        );
    }
  }
  const status = filters.calls?.status;
  if (status !== undefined && !Object.hasOwn(callStatuses, status))
    throw new Error(
      `Invalid search calls.status: ${status}. Use attended, missed or unattended.`,
    );
}

/** Drop the keys whose value is `undefined`, so the request carries only what was set. */
function defined<T extends object>(value: T): T {
  return Object.fromEntries(
    Object.entries(value).filter(([, field]) => field !== undefined),
  ) as T;
}

/** The request filters for the per-kind options, on top of `filters`. */
export function withKindFilters(
  filters: EntityFilters,
  { channels, documents, calls, calendarEvents }: KindFilters,
): EntityFilters {
  const scoped = { ...filters };
  if (channels)
    scoped.channel_filters = defined({
      ...scoped.channel_filters,
      sender_ids: ids(channels.senders),
      mentions: ids(channels.mentions),
      thread_ids: ids(channels.threads),
      channel_ids: ids(channels.channels),
      channel_types: channels.channelTypes?.length
        ? channels.channelTypes
        : undefined,
      created_after: instant('channels.since', channels.since),
      created_before: instant('channels.until', channels.until),
    });
  if (documents)
    scoped.document_filters = defined({
      ...scoped.document_filters,
      owners: ids(documents.owners),
      project_ids: ids(documents.projects),
    });
  if (calls)
    scoped.call_filters = defined({
      ...scoped.call_filters,
      speaker_ids: ids(calls.speakers),
      channel_ids: ids(calls.channels),
      status: calls.status ? callStatuses[calls.status] : undefined,
    });
  if (calendarEvents)
    scoped.calendar_event_filters = defined({
      ...scoped.calendar_event_filters,
      attendees: calendarEvents.attendees?.length
        ? calendarEvents.attendees
        : undefined,
      organizers: calendarEvents.organizers?.length
        ? calendarEvents.organizers
        : undefined,
    });
  return scoped;
}
