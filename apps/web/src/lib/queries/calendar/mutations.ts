import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { type MutationCallbacks, withCallbacks } from '@queries/utils';
import type { CalendarEvent as CalendarEventEntity } from '@service-calendar/generated/schemas/calendarEvent';
import type { CalendarGuestInputBody } from '@service-calendar/generated/schemas/calendarGuestInputBody';
import { CalendarMutationErrorCode } from '@service-calendar/generated/schemas/calendarMutationErrorCode';
import type { CreateCalendarEventRequest } from '@service-calendar/generated/schemas/createCalendarEventRequest';
import type { UpdateCalendarEventRequest } from '@service-calendar/generated/schemas/updateCalendarEventRequest';
import type { VisibleCalendar } from '@service-calendar/generated/schemas/visibleCalendar';
import {
  type CalendarDeletionScope,
  type CalendarInviteScope,
  type CalendarRsvpScope,
  type CalendarUpdateScope,
  emailClient,
} from '@service-email/client';
import type { AttendeeResponseStatus } from '@service-storage/generated/schemas/attendeeResponseStatus';
import type { CalendarEventSourceContent } from '@service-storage/generated/schemas/calendarEventSourceContent';
import type { CalendarOccurrenceItem } from '@service-storage/generated/schemas/calendarOccurrenceItem';
import type { EventTime } from '@service-storage/generated/schemas/eventTime';
import { useMutation } from '@tanstack/solid-query';
import {
  currentQueryAccount,
  type QueryAccount,
  queryAccountSession,
} from '../auth/account-scope';
import { answeringGraphqlCalendarHost } from './graphql/flag';
import {
  CalendarMutationError,
  committedEvent,
  createdCalendarEventId,
  executeGraphqlCreate,
  executeGraphqlDelete,
  executeGraphqlInviteGuests,
  executeGraphqlRsvp,
  executeGraphqlUpdate,
  isCalendarEventCreating,
  type QueuedCalendarAnswer,
  type QueuedCalendarDeleteAnswer,
  startRestCreate,
  withServerEventId,
} from './graphql/mutations';
import { activeCalendarSyncController } from './graphql/sync-controller';
import {
  type CalendarInvitationsData,
  invalidateCalendarInvitations,
} from './invitations';
import { calendarKeys, RSVP_MUTATION_KEY } from './keys';
import { invalidateCalendarEventPreviews } from './mention-preview';
import {
  type CalendarOccurrencesData,
  holdOccurrencePatch,
  holdShownEvent,
  invalidateCalendarOccurrences,
  landShownEvent,
  patchOccurrenceViewports,
  showCreatedOccurrence,
} from './occurrences';

export type {
  CreateCalendarEventRequest,
  UpdateCalendarEventRequest,
} from '@service-calendar/generated/schemas';

type CalendarMutationContext = { rollback: () => void };

/** A write's context while its patch is held over the week's reads. */
type WeekPatchContext = CalendarMutationContext & {
  release: () => void;
  drop: () => void;
};

/**
 * Moves when a write starts patching the occurrence viewports. A refresh
 * from an earlier write drops its refetch once this has moved: the server
 * may not have the newer write yet, so the refetch could undo its optimistic
 * patch, and the newer write refreshes the viewports itself once it settles.
 */
let occurrenceWriteRevision = 0;

/**
 * Optimistically rewrite every cached occurrence viewport (each visible
 * range is its own cache entry) and return a rollback that takes the patch
 * back off them (`patchOccurrenceViewports`). Reads that answer before the
 * write settles keep the patch; `release` once it settles.
 */
async function patchOccurrenceCaches(
  update: (items: CalendarOccurrenceItem[]) => CalendarOccurrenceItem[]
): Promise<WeekPatchContext> {
  const session = queryAccountSession();
  occurrenceWriteRevision += 1;
  await queryClient.cancelQueries({
    queryKey: calendarKeys.occurrences._def,
  });
  const patched = patchOccurrenceViewports(queryClient, update, session);
  return {
    rollback: patched.undo,
    release: patched.release,
    drop: patched.drop,
  };
}

/**
 * Refreshes what a settled write can change without holding the mutation
 * open: the write is done once the provider answers, while a delta sync can
 * queue behind other cache work for many seconds.
 */
function refreshAfterWrite(eventId: string) {
  fireAndForget(invalidateCalendarInvitations(), 'calendar-mutations');
  invalidateCalendarEventPreviews(eventId);
  refreshOccurrencesAfterWrite();
}

/** Rereads the weeks unless a later write's own refresh supersedes it. */
function refreshOccurrencesAfterWrite() {
  const revision = occurrenceWriteRevision;
  fireAndForget(
    invalidateCalendarOccurrences(() => revision === occurrenceWriteRevision),
    'calendar-mutations'
  );
}

function patchEventItems(
  eventId: string,
  patch: (item: CalendarOccurrenceItem) => CalendarOccurrenceItem
) {
  return (items: CalendarOccurrenceItem[]) =>
    items.some((item) => item.event.id === eventId)
      ? items.map((item) => (item.event.id === eventId ? patch(item) : item))
      : items;
}

export interface RsvpCalendarEventArgs {
  respondingEmail?: string;
  eventId: string;
  response: Exclude<AttendeeResponseStatus, 'needs_action'>;
  /** How much of a recurring series to answer for; defaults to all of it. */
  scope?: CalendarRsvpScope;
  /** Original-start key of the occurrence a scoped response targets. */
  recurrenceId?: string;
  /** Cache key of the occurrence, for the optimistic update. */
  occurrenceKey?: string;
}

/**
 * Whether a cached occurrence is covered by a scoped response. An omitted
 * scope with a recurrenceId is occurrence-scoped, matching the API default.
 */
function answeredByRsvp(
  item: CalendarOccurrenceItem,
  args: RsvpCalendarEventArgs
): boolean {
  if (item.event.id !== args.eventId) return false;
  if (
    args.scope === 'this_event' ||
    (args.scope === undefined && args.recurrenceId !== undefined)
  ) {
    return (
      args.occurrenceKey !== undefined &&
      item.occurrence.occurrenceKey === args.occurrenceKey
    );
  }
  return true;
}

type RsvpCallbacks = MutationCallbacks<
  CalendarEventEntity | undefined,
  Error,
  RsvpCalendarEventArgs,
  RsvpMutationContext
>;

type RsvpMutationContext = CalendarMutationContext & {
  /** Drops this mutation's writer stamps once it has settled. */
  release: () => void;
};

let rsvpRevisionCounter = 0;
/**
 * Latest optimistic writer per (event, occurrence, attendee). Value equality cannot
 * tell overlapping same-response mutations apart, so rollback ownership is
 * tracked explicitly: an older mutation's failure must not revert an
 * occurrence a newer mutation has since answered.
 */
const rsvpLastWriter = new Map<string, number>();
/**
 * Answers whose held patch can still apply, oldest first, until none is out.
 * A held answer gives way to any newer answer here for the same occurrence and
 * attendee, settled or not, so an older answer never shows over a newer one.
 */
const rsvpAnswers: {
  revision: number;
  args: RsvpCalendarEventArgs;
  settled: boolean;
}[] = [];

function respondingAttendee(
  item: CalendarOccurrenceItem,
  args: RsvpCalendarEventArgs
) {
  return item.event.attendees.find((attendee) =>
    args.respondingEmail
      ? attendee.email.toLowerCase() === args.respondingEmail.toLowerCase()
      : attendee.isSelf
  );
}

function rsvpWriterKey(
  item: CalendarOccurrenceItem,
  args: RsvpCalendarEventArgs
) {
  const attendee = respondingAttendee(item, args);
  return JSON.stringify([
    item.event.id,
    item.occurrence.occurrenceKey,
    attendee?.email.toLowerCase(),
  ]);
}

function answeredSince(
  item: CalendarOccurrenceItem,
  args: RsvpCalendarEventArgs,
  revision: number
) {
  const key = rsvpWriterKey(item, args);
  return rsvpAnswers.some(
    (answer) =>
      answer.revision > revision &&
      answeredByRsvp(item, answer.args) &&
      rsvpWriterKey(item, answer.args) === key
  );
}

function withResponse(
  item: CalendarOccurrenceItem,
  args: RsvpCalendarEventArgs,
  response: AttendeeResponseStatus
): CalendarOccurrenceItem {
  const selected = respondingAttendee(item, args);
  if (!selected) return item;
  return {
    ...item,
    event: {
      ...item.event,
      attendees: item.event.attendees.map((attendee) =>
        attendee === selected
          ? { ...attendee, responseStatus: response }
          : attendee
      ),
    },
  };
}

function patchOccurrenceQueries(
  update: (items: CalendarOccurrenceItem[]) => CalendarOccurrenceItem[]
) {
  queryClient.setQueriesData<CalendarOccurrencesData>(
    { queryKey: calendarKeys.occurrences._def },
    (old) => {
      if (!old) return old;
      const items = update(old.items);
      return items === old.items ? old : { ...old, items };
    }
  );
}

/** RSVP updates share writer ownership across viewport and invitation projections. */
function patchRsvpQueries(
  update: (items: CalendarOccurrenceItem[]) => CalendarOccurrenceItem[]
) {
  patchOccurrenceQueries(update);
  queryClient.setQueriesData<CalendarInvitationsData>(
    { queryKey: calendarKeys.invitations._def },
    (old) => {
      if (!old) return old;
      let changed = false;
      const next = Object.fromEntries(
        Object.entries(old).map(([id, item]) => {
          if (item.kind !== 'resolved') return [id, item];
          const current = { event: item.event, occurrence: item.occurrence };
          const [updated] = update([current]);
          if (updated === current) return [id, item];
          changed = true;
          return [
            id,
            { ...item, event: updated.event, occurrence: updated.occurrence },
          ];
        })
      );
      // Writing an unaffected thread would also clear its failed-refresh state.
      return changed ? next : undefined;
    }
  );
}

/** Previous self responses of the occurrences a scoped answer covers. */
function readAnsweredResponses(
  args: RsvpCalendarEventArgs
): Map<string, AttendeeResponseStatus> {
  const previous = new Map<string, AttendeeResponseStatus>();
  const occurrences = queryClient
    .getQueriesData<CalendarOccurrencesData>({
      queryKey: calendarKeys.occurrences._def,
    })
    .flatMap(([, data]) => data?.items ?? []);
  const invitations = queryClient
    .getQueriesData<CalendarInvitationsData>({
      queryKey: calendarKeys.invitations._def,
    })
    .flatMap(([, data]) => Object.values(data ?? {}))
    .filter((item) => item.kind === 'resolved');
  for (const item of [...occurrences, ...invitations]) {
    if (!answeredByRsvp(item, args)) continue;
    const key = rsvpWriterKey(item, args);
    const response = respondingAttendee(item, args)?.responseStatus;
    if (response !== undefined && !previous.has(key))
      previous.set(key, response);
  }
  return previous;
}

/**
 * Sets the viewer's RSVP for one occurrence or the whole series. Google
 * records an occurrence-scoped response as an exception instance, so the
 * answer can differ per occurrence.
 *
 * The buttons stay enabled while the request is in flight (the round trip
 * writes through to the provider, which takes seconds), so overlapping
 * mutations are expected: the rollback restores only the occurrences this
 * mutation still owns per the writer stamps, and only the last mutation to
 * settle refetches — otherwise an earlier settle would clobber a later
 * mutation's optimistic state with stale server data.
 */
export function useRsvpCalendarEventMutation(callbacks?: RsvpCallbacks) {
  return useMutation(() => ({
    mutationKey: RSVP_MUTATION_KEY,
    mutationFn: async (args: RsvpCalendarEventArgs) => {
      const host = answeringGraphqlCalendarHost();
      if (host) return committedEvent(await executeGraphqlRsvp(host, args));
      const { eventId } = withServerEventId(args);
      return await throwOnErr(() =>
        emailClient.rsvpCalendarEvent(eventId, {
          response: args.response,
          respondingEmail: args.respondingEmail,
          scope: args.scope,
          recurrenceId: args.recurrenceId,
        })
      );
    },
    ...withCallbacks<
      CalendarEventEntity | undefined,
      Error,
      RsvpCalendarEventArgs,
      RsvpMutationContext
    >(
      {
        onMutate: async (args) => {
          const session = queryAccountSession();
          occurrenceWriteRevision += 1;
          const revision = ++rsvpRevisionCounter;
          await queryClient.cancelQueries({
            queryKey: calendarKeys.occurrences._def,
          });
          await queryClient.cancelQueries({
            queryKey: calendarKeys.invitations._def,
          });
          const previous = readAnsweredResponses(args);
          for (const key of previous.keys()) {
            rsvpLastWriter.set(key, revision);
          }
          patchRsvpQueries((items) =>
            items.map((item) =>
              answeredByRsvp(item, args)
                ? withResponse(item, args, args.response)
                : item
            )
          );
          rsvpAnswers.push({ revision, args, settled: false });
          const held = holdOccurrencePatch(
            (items) =>
              items.map((item) =>
                answeredByRsvp(item, args) &&
                !answeredSince(item, args, revision)
                  ? withResponse(item, args, args.response)
                  : item
              ),
            session
          );
          return {
            rollback: () => {
              held.drop();
              const failed = rsvpAnswers.findIndex(
                (answer) => answer.revision === revision
              );
              if (failed !== -1) rsvpAnswers.splice(failed, 1);
              patchRsvpQueries((items) =>
                items.map((item) => {
                  if (!answeredByRsvp(item, args)) return item;
                  const key = rsvpWriterKey(item, args);
                  if (rsvpLastWriter.get(key) !== revision) {
                    return item;
                  }
                  const restored = previous.get(key);
                  if (restored === undefined) return item;
                  if (
                    respondingAttendee(item, args)?.responseStatus !==
                    args.response
                  )
                    return item;
                  return withResponse(item, args, restored);
                })
              );
            },
            release: () => {
              held.release();
              const own = rsvpAnswers.find(
                (answer) => answer.revision === revision
              );
              if (own) own.settled = true;
              if (rsvpAnswers.every((answer) => answer.settled)) {
                rsvpAnswers.length = 0;
              }
              for (const key of previous.keys()) {
                if (rsvpLastWriter.get(key) === revision) {
                  rsvpLastWriter.delete(key);
                }
              }
            },
          };
        },
        onSuccess: (_data, args) => {
          analytics.track('calendar_event_rsvp', {
            response: args.response,
            scope: args.scope ?? (args.recurrenceId ? 'this_event' : 'all'),
          });
        },
        onError: (_error, _args, context) => context?.rollback(),
        onSettled: (_data, _error, args, context) => {
          context?.release();
          if (queryClient.isMutating({ mutationKey: RSVP_MUTATION_KEY }) > 1) {
            return;
          }
          fireAndForget(invalidateCalendarInvitations(), 'calendar-mutations');
          invalidateCalendarEventPreviews(args.eventId);
          return invalidateCalendarOccurrences();
        },
      },
      callbacks
    ),
  }));
}

export interface InviteCalendarEventGuestsArgs {
  eventId: string;
  /** Calendar whose copy the invitation goes through. Omit for the canonical copy. */
  calendarId?: string;
  guests: CalendarGuestInputBody[];
  /** How much of a recurring series gains the guests; defaults to all of it. */
  scope?: CalendarInviteScope;
  /** Original-start key of the occurrence a scoped invitation targets. */
  recurrenceId?: string;
  /** Cache key of the occurrence, for the optimistic update. */
  occurrenceKey?: string;
  /** Runs once the invitation is saved locally and queued, before the server answers. */
  onAccepted?: () => void;
}

/** The cached item with invited guests appended as unanswered. */
function withInvitedGuests(
  item: CalendarOccurrenceItem,
  guests: readonly CalendarGuestInputBody[]
): CalendarOccurrenceItem {
  const present = new Set(
    item.event.attendees.map((attendee) => attendee.email.toLowerCase())
  );
  const added = guests.filter(
    (guest) => !present.has(guest.email.toLowerCase())
  );
  if (added.length === 0) return item;
  return {
    ...item,
    event: {
      ...item.event,
      attendees: [
        ...item.event.attendees,
        ...added.map((guest) => ({
          email: guest.email,
          responseStatus: 'needs_action' as const,
          isOrganizer: false,
          isOptional: guest.optional ?? false,
          isSelf: false,
        })),
      ],
    },
  };
}

function hasCalendarMutationCode(
  error: unknown,
  code: CalendarMutationErrorCode
): boolean {
  return (
    thrownResultErrorHasCode(error, code) ||
    (error instanceof CalendarMutationError && error.code === code)
  );
}

/** Whether a write failed because the organizer does not let the viewer invite guests. */
export function isGuestInviteRefused(error: unknown): boolean {
  return hasCalendarMutationCode(
    error,
    CalendarMutationErrorCode.guests_cannot_invite
  );
}

/** Whether an invitation failed because the organizer hides the guest list from the viewer. */
export function isGuestListHiddenRefusal(error: unknown): boolean {
  return hasCalendarMutationCode(
    error,
    CalendarMutationErrorCode.guest_list_hidden
  );
}

/** Whether a write failed because the organizer does not let the viewer change the event. */
export function isGuestEditRefused(error: unknown): boolean {
  return hasCalendarMutationCode(
    error,
    CalendarMutationErrorCode.guests_cannot_modify
  );
}

/** Whether a write failed because the event, or the occurrence it named, was removed elsewhere. */
export function isCalendarEventGone(error: unknown): boolean {
  return (
    hasCalendarMutationCode(error, CalendarMutationErrorCode.not_found) ||
    hasCalendarMutationCode(
      error,
      CalendarMutationErrorCode.occurrence_not_found
    )
  );
}

/**
 * Whether an invitation reached the provider, or waits in the durable queue
 * until the cache reconnects.
 */
export type InviteCalendarEventGuestsOutcome = 'sent' | 'queued';

type InviteCallbacks = MutationCallbacks<
  InviteCalendarEventGuestsOutcome,
  Error,
  InviteCalendarEventGuestsArgs,
  WeekPatchContext
>;

async function inviteCalendarEventGuests(
  args: InviteCalendarEventGuestsArgs
): Promise<InviteCalendarEventGuestsOutcome> {
  return Telemetry.span('calendar.invite_guests', async (span) => {
    const host = answeringGraphqlCalendarHost();
    span.setAttr('calendar.event_id', args.eventId);
    span.setAttr('calendar.invite.guest_count', args.guests.length);
    span.setAttr('calendar.invite.scope', args.scope ?? 'all');
    span.setAttr(
      'calendar.invite.one_occurrence',
      args.recurrenceId !== undefined
    );
    span.setAttr('calendar.transport', host ? 'graphql' : 'rest');
    try {
      if (host) {
        const outcome = await executeGraphqlInviteGuests(host, args);
        const result = outcome.kind === 'queued' ? 'queued' : 'sent';
        span.setAttr('calendar.invite.outcome', result);
        return result;
      }
      const { eventId } = withServerEventId(args);
      await throwOnErr(() =>
        emailClient.inviteCalendarEventGuests(eventId, {
          calendarId: args.calendarId,
          guests: args.guests,
          scope: args.scope,
          recurrenceId: args.recurrenceId,
        })
      );
      span.setAttr('calendar.invite.outcome', 'sent');
      return 'sent';
    } catch (error) {
      const refused =
        isGuestInviteRefused(error) || isGuestListHiddenRefusal(error);
      span.setAttr('calendar.invite.outcome', refused ? 'refused' : 'failed');
      // Provider messages can quote addresses; record only the category.
      span.error(
        refused ? 'Guest invitation refused' : 'Guest invitation failed'
      );
      throw error;
    }
  });
}

/**
 * Adds guests without replacing the guest list, so a guest the organizer
 * lets invite can use it. The new guests show at once as unanswered on the
 * occurrences the scope covers.
 */
export function useInviteCalendarEventGuestsMutation(
  callbacks?: InviteCallbacks
) {
  return useMutation(() => ({
    mutationFn: inviteCalendarEventGuests,
    ...withCallbacks<
      InviteCalendarEventGuestsOutcome,
      Error,
      InviteCalendarEventGuestsArgs,
      WeekPatchContext
    >(
      {
        onMutate: (args) =>
          patchOccurrenceCaches(
            patchEventItems(args.eventId, (item) =>
              args.scope === 'this_event' &&
              item.occurrence.occurrenceKey !== args.occurrenceKey
                ? item
                : withInvitedGuests(item, args.guests)
            )
          ),
        onError: (_error, _args, context) => context?.rollback(),
        onSettled: (_data, _error, args, context) => {
          context?.release();
          refreshAfterWrite(args.eventId);
        },
      },
      callbacks
    ),
  }));
}

export interface DeleteCalendarEventArgs {
  eventId: string;
  /** Calendar whose copy of the event is deleted. Omit for the canonical copy. */
  calendarId?: string;
  /** How much of a recurring series to remove; defaults to all of it. */
  scope?: CalendarDeletionScope;
  /** Original-start key of the occurrence a scoped deletion targets. */
  recurrenceId?: string;
  /** Cache key of the occurrence, for the optimistic update. */
  occurrenceKey?: string;
  /**
   * Runs when the server refuses a delete the queue held after the delete
   * was reported done; the event is back on the calendar by then.
   */
  onRefused?: (error: Error) => void;
}

function survivesDeletion(
  item: CalendarOccurrenceItem,
  args: DeleteCalendarEventArgs
): boolean {
  if (item.event.id !== args.eventId) return true;
  if (args.scope === 'this_event') {
    return item.occurrence.occurrenceKey !== args.occurrenceKey;
  }
  if (args.scope === 'this_and_following' && args.occurrenceKey !== undefined) {
    // Occurrence keys within one event share a format, so ordering is
    // lexicographic.
    return item.occurrence.occurrenceKey < args.occurrenceKey;
  }
  return false;
}

/** The entity fields the server re-projects from the copy that becomes canonical. */
function canonicalContentOf(
  copy: CalendarEventSourceContent
): Partial<CalendarOccurrenceItem['event']> {
  return {
    calendarId: copy.calendarId,
    title: copy.title,
    description: copy.description,
    location: copy.location,
    eventType: copy.eventType,
    reminders: copy.reminders,
    isReadOnly: copy.isReadOnly,
    transparency: copy.transparency,
    visibility: copy.visibility,
    creatorName: copy.creatorName,
    creatorEmail: copy.creatorEmail,
  };
}

/**
 * Cached items after an optimistic deletion. Deleting a whole event that is
 * one copy among several retires only that copy at the provider, so the
 * event stays under its remaining calendars with that copy dropped and, when
 * the copy was canonical, the entity re-projected from the next one; an
 * event without that copy is left as it is. Everything else removes the
 * covered occurrences.
 */
function applyDeletion(
  items: CalendarOccurrenceItem[],
  args: DeleteCalendarEventArgs
): CalendarOccurrenceItem[] {
  if (!items.some((item) => item.event.id === args.eventId)) return items;
  return items.flatMap((item) => {
    if (item.event.id !== args.eventId) return [item];
    const sources = item.event.sources ?? [];
    const targetCalendarId = args.calendarId ?? sources[0]?.calendarId;
    const remaining = sources.filter(
      (copy) => copy.calendarId !== targetCalendarId
    );
    const [nextCanonical] = remaining;
    const copyGone =
      (args.scope ?? 'all') === 'all' &&
      sources.length > 0 &&
      remaining.length === sources.length;
    if (copyGone) return [item];
    if (
      (args.scope ?? 'all') !== 'all' ||
      !nextCanonical ||
      remaining.length === sources.length
    ) {
      return survivesDeletion(item, args) ? [item] : [];
    }
    const removesCanonical = targetCalendarId === sources[0]?.calendarId;
    return [
      {
        ...item,
        event: {
          ...item.event,
          ...(removesCanonical ? canonicalContentOf(nextCanonical) : {}),
          sources: remaining,
        },
      },
    ];
  });
}

/**
 * The deletion as a patch that gives the same items however often it runs,
 * since it is held over answers that may already hold it: the copy it
 * removes is chosen once.
 */
function deletionPatch(args: DeleteCalendarEventArgs) {
  let calendarId = args.calendarId;
  return (items: CalendarOccurrenceItem[]) => {
    calendarId ??= items.find((item) => item.event.id === args.eventId)?.event
      .sources?.[0]?.calendarId;
    return applyDeletion(items, { ...args, calendarId });
  };
}

/** A delete the queue holds carries the server's later answer. */
type DeleteResult = { answer?: Promise<QueuedCalendarDeleteAnswer> };

type DeleteCallbacks = MutationCallbacks<
  DeleteResult,
  Error,
  DeleteCalendarEventArgs,
  WeekPatchContext
>;

async function deleteCalendarEvent(
  args: DeleteCalendarEventArgs
): Promise<DeleteResult> {
  return Telemetry.span('calendar.delete_event', async (span) => {
    const host = answeringGraphqlCalendarHost();
    span.setAttr('calendar.event_id', args.eventId);
    span.setAttr('calendar.delete.scope', args.scope ?? 'all');
    span.setAttr('calendar.transport', host ? 'graphql' : 'rest');
    try {
      if (host) {
        const outcome = await executeGraphqlDelete(host, args, { trace: span });
        span.setAttr('calendar.delete.disposition', outcome.kind);
        if (outcome.kind === 'queued') {
          span.setAttr('mutation_queue.item_id', outcome.mutationUuid);
          fireAndForget(
            followQueuedDelete(span, { args, answer: outcome.answer }),
            'calendar.delete_event'
          );
          return { answer: outcome.answer };
        }
        return {};
      }
      const { eventId } = withServerEventId(args);
      await throwOnErr(() =>
        emailClient.deleteCalendarEvent(eventId, {
          calendarId: args.calendarId,
          scope: args.scope,
          recurrenceId: args.recurrenceId,
        })
      );
      return {};
    } catch (error) {
      // Provider messages can quote addresses; record only the category.
      span.error('Calendar event delete failed');
      throw error;
    }
  });
}

/**
 * A delete the queue held was reported done. One the server refuses later
 * is undone in the cache, so the calendar reads again and whoever deleted it
 * hears why. One that found the event already gone is done: the calendar
 * catches up with the server, which no longer has it.
 */
async function followQueuedDelete(
  trace: Span,
  {
    args,
    answer,
  }: {
    args: DeleteCalendarEventArgs;
    answer: Promise<QueuedCalendarDeleteAnswer>;
  }
): Promise<void> {
  const queuedAt = Date.now();
  const answered = await answer;
  // Opened on the answer, not held open while the device may be offline.
  const span = trace.run(() =>
    Telemetry.span('calendar.delete_event.answer', { startTime: queuedAt })
  );
  span.setAttr('calendar.event_id', args.eventId);
  span.setAttr('calendar.delete.outcome', answered.kind);
  if (answered.kind === 'refused') {
    if (answered.error.code)
      span.setAttr('calendar.error_code', answered.error.code);
    span.error('Queued calendar event delete refused');
  }
  span.end();
  if (answered.kind === 'gone') {
    activeCalendarSyncController()?.markStale('poke');
    refreshAfterWrite(args.eventId);
  }
  if (answered.kind === 'refused') {
    refreshAfterWrite(args.eventId);
    args.onRefused?.(answered.error);
  }
}

/**
 * A queued delete settles before the server has it, so its patch is held
 * until the server answers, and dropped if the server refuses it.
 */
async function holdUntilAnswered(
  answer: Promise<QueuedCalendarDeleteAnswer>,
  context: WeekPatchContext | undefined
) {
  const answered = await answer;
  if (answered.kind === 'refused') context?.drop();
  else context?.release();
}

/** Deletes an event (a recurring event's entire series) at the provider. */
export function useDeleteCalendarEventMutation(callbacks?: DeleteCallbacks) {
  return useMutation(() => ({
    mutationFn: deleteCalendarEvent,
    ...withCallbacks<
      DeleteResult,
      Error,
      DeleteCalendarEventArgs,
      WeekPatchContext
    >(
      {
        onMutate: (args) => patchOccurrenceCaches(deletionPatch(args)),
        onError: (_error, _args, context) => context?.rollback(),
        onSettled: (data, _error, args, context) => {
          if (data?.answer) {
            fireAndForget(
              holdUntilAnswered(data.answer, context),
              'calendar.delete_event'
            );
          } else {
            context?.release();
          }
          refreshAfterWrite(args.eventId);
        },
      },
      callbacks
    ),
  }));
}

export interface UpdateCalendarEventArgs {
  eventId: string;
  /** Calendar whose copy of the event is patched. Omit for the canonical copy. */
  calendarId?: string;
  /** How much of a recurring series to patch; defaults to all of it. */
  scope?: CalendarUpdateScope;
  /** Original-start key of the occurrence a scoped update targets. */
  recurrenceId?: string;
  /** Cache key of the occurrence a scoped update targets, for the optimistic update. */
  occurrenceKey?: string;
  patch: Omit<
    UpdateCalendarEventRequest,
    'calendarId' | 'scope' | 'recurrenceId'
  >;
  /** Runs once the update is saved locally and queued, before the server answers. */
  onAccepted?: () => void;
}

type UpdateCallbacks = MutationCallbacks<
  CalendarEventEntity | undefined,
  Error,
  UpdateCalendarEventArgs,
  WeekPatchContext
>;

/** The per-copy fields a patch rewrites on one copy of the event. */
function applyCopyPatch<
  T extends Pick<
    CalendarEventEntity,
    'title' | 'description' | 'location' | 'reminders' | 'visibility'
  >,
>(copy: T, patch: UpdateCalendarEventArgs['patch']): T {
  const next = { ...copy };
  if (patch.title !== undefined && patch.title !== null) {
    next.title = patch.title;
  }
  if (patch.description !== undefined) {
    next.description = patch.description;
  }
  if (patch.location !== undefined) {
    next.location = patch.location;
  }
  if (patch.visibility !== undefined && patch.visibility !== null) {
    next.visibility = patch.visibility;
  }
  if (patch.reminders !== undefined && patch.reminders !== null) {
    next.reminders = patch.reminders;
  }
  return next;
}

/**
 * Applies the field patch to a cached item. Per-copy fields land on the
 * addressed copy — the named calendar's, else the canonical (first) one —
 * and on the entity when that copy is canonical, mirroring how the server
 * records them. Times are only patched through to standalone occurrences —
 * recurring expansion is the provider's job, so recurring series keep their
 * cached instances until the refetch lands.
 */
function applyEventPatch(
  item: CalendarOccurrenceItem,
  args: UpdateCalendarEventArgs
): CalendarOccurrenceItem {
  const { patch } = args;
  const sources = item.event.sources ?? [];
  const targetCalendarId = args.calendarId ?? sources[0]?.calendarId;
  const patchesCanonical =
    sources.length === 0 || targetCalendarId === sources[0]?.calendarId;
  const event = patchesCanonical
    ? applyCopyPatch(item.event, patch)
    : { ...item.event };
  if (patch.guestPolicy && patchesCanonical) {
    event.guestPolicy = patch.guestPolicy;
  }
  if (sources.length > 0) {
    event.sources = sources.map((copy) =>
      copy.calendarId === targetCalendarId ? applyCopyPatch(copy, patch) : copy
    );
  }
  const time = patch.time ?? undefined;
  const isStandalone =
    event.recurrenceLines.length === 0 &&
    (item.occurrence.recurrenceId === undefined ||
      item.occurrence.recurrenceId === null);
  let occurrence = item.occurrence;
  if (time) {
    event.time = time as EventTime;
    if (isStandalone) {
      occurrence = { ...occurrence, time: time as EventTime };
    }
  }
  return { ...item, event, occurrence };
}

async function updateCalendarEvent(
  args: UpdateCalendarEventArgs
): Promise<CalendarEventEntity | undefined> {
  return Telemetry.span('calendar.update_event', async (span) => {
    // The REST update can create and attach a Macro call atomically; the queued
    // GraphQL update has no macroCall field and must not silently drop that intent.
    const host = args.patch.macroCall
      ? undefined
      : answeringGraphqlCalendarHost();
    span.setAttr('calendar.event_id', args.eventId);
    span.setAttr('calendar.update.scope', args.scope ?? 'all');
    span.setAttr('calendar.transport', host ? 'graphql' : 'rest');
    try {
      if (host) return committedEvent(await executeGraphqlUpdate(host, args));
      const { eventId } = withServerEventId(args);
      return await throwOnErr(() =>
        emailClient.updateCalendarEvent(eventId, {
          ...args.patch,
          calendarId: args.calendarId,
          scope: args.scope,
          recurrenceId: args.recurrenceId,
        })
      );
    } catch (error) {
      // Provider messages can quote addresses; record only the category.
      span.error('Calendar event update failed');
      throw error;
    }
  });
}

/**
 * Patches event fields. A recurring event patches the whole series by
 * default; a `this_event` scope writes the patch as a single-occurrence
 * exception addressed by `recurrenceId`, so the optimistic update lands on
 * that occurrence alone.
 */
export function useUpdateCalendarEventMutation(callbacks?: UpdateCallbacks) {
  return useMutation(() => ({
    mutationFn: updateCalendarEvent,
    ...withCallbacks<
      CalendarEventEntity | undefined,
      Error,
      UpdateCalendarEventArgs,
      WeekPatchContext
    >(
      {
        onMutate: (args) => {
          const patchesOneOccurrence =
            args.scope === 'this_event' && args.occurrenceKey !== undefined;
          // Held over later answers: the copy it edits is chosen once.
          let calendarId = args.calendarId;
          return patchOccurrenceCaches(
            patchEventItems(args.eventId, (item) => {
              calendarId ??= item.event.sources?.[0]?.calendarId;
              return patchesOneOccurrence &&
                item.occurrence.occurrenceKey !== args.occurrenceKey
                ? item
                : applyEventPatch(item, { ...args, calendarId });
            })
          );
        },
        onError: (_error, _args, context) => context?.rollback(),
        onSettled: (_data, _error, args, context) => {
          context?.release();
          refreshAfterWrite(args.eventId);
        },
      },
      callbacks
    ),
  }));
}

/**
 * The id the server issued for a created event, or undefined while the
 * create still waits in the queue under a local id.
 */
export function serverIssuedEventId(eventId: string): string | undefined {
  const landed = createdCalendarEventId(eventId);
  if (landed) return landed;
  return isCalendarEventCreating(eventId) ? undefined : eventId;
}

export type CreateCalendarEventArgs = CreateCalendarEventRequest & {
  /**
   * Runs with the event, and the occurrence it starts with, under its local
   * id once the create is saved locally and queued, before the server
   * answers. Never runs over REST.
   */
  onAccepted?: (
    event: CalendarEventEntity,
    occurrence: CalendarOccurrenceItem
  ) => void;
  /**
   * Runs when the server refuses a create the queue held after it was
   * reported saved; the event has left the calendar by then.
   */
  onRefused?: (error: Error) => void;
  /**
   * The calendar `calendarId` names, as the caller already holds it: the
   * local copy takes its account, organizer and guest policy from it. Without
   * it the copy carries only `calendarId` until the server's copy lands.
   * Never sent.
   */
  calendar?: Pick<
    VisibleCalendar,
    'id' | 'emailLinkId' | 'emailAddress' | 'capabilities'
  >;
};

async function createCalendarEvent(
  args: CreateCalendarEventArgs
): Promise<CalendarEventEntity | undefined> {
  return Telemetry.span('calendar.create_event', async (span) => {
    const account = currentQueryAccount();
    const host = answeringGraphqlCalendarHost();
    span.setAttr('calendar.transport', host ? 'graphql' : 'rest');
    let shown: ReturnType<typeof holdShownEvent> | undefined;
    let started: ReturnType<typeof startRestCreate> | undefined;
    try {
      if (host) {
        const created = await executeGraphqlCreate(
          {
            ...args,
            onAccepted: (event, occurrence) => {
              shown = showLocalCreate(span, event, occurrence, account);
              args.onAccepted?.(event, occurrence);
            },
          },
          undefined,
          host
        );
        span.setAttr('calendar.create.disposition', created.outcome.kind);
        if (created.answer)
          fireAndForget(
            followQueuedCreate(span, args, created.answer, shown),
            'calendar.create_event'
          );
        else shown?.release();
        return created.event;
      }
      const {
        onAccepted: _accepted,
        onRefused: _refused,
        calendar: _calendar,
        ...request
      } = args;
      started = startRestCreate(args);
      shown = showLocalCreate(span, started.event, started.occurrence, account);
      const created = await throwOnErr(() =>
        emailClient.createCalendarEvent(request)
      );
      started.land(created.id);
      landShownEvent(queryClient, started.event.id, created.id);
      shown.release();
      return created;
    } catch (error) {
      started?.fail();
      shown?.drop();
      // Provider messages can quote addresses; record only the category.
      span.error('Calendar event create failed');
      throw error;
    }
  });
}

/**
 * Shows a created event's local copy on each week whose dates hold it, and
 * keeps it there until its create is answered.
 */
function showLocalCreate(
  span: Span,
  event: CalendarEventEntity,
  occurrence: CalendarOccurrenceItem,
  account: QueryAccount | undefined
) {
  span.setAttr(
    'calendar.create.shown_viewports',
    showCreatedOccurrence(queryClient, occurrence, account)
  );
  return holdShownEvent(
    queryClient,
    {
      ids: () => {
        const landed = createdCalendarEventId(event.id);
        return landed ? [event.id, landed] : [event.id];
      },
      live: () =>
        isCalendarEventCreating(event.id) ||
        createdCalendarEventId(event.id) !== undefined,
      sent: {
        title: event.title,
        calendarId: event.calendarId,
        time: event.time,
      },
    },
    account?.session
  );
}

/**
 * A create the queue held was reported saved. The calendar keeps showing it
 * until the server answers; one the server refuses then leaves the calendar,
 * and whoever created it hears why.
 */
async function followQueuedCreate(
  trace: Span,
  args: CreateCalendarEventArgs,
  answer: Promise<QueuedCalendarAnswer>,
  shown: ReturnType<typeof holdShownEvent> | undefined
): Promise<void> {
  const queuedAt = Date.now();
  const answered = await answer;
  if (answered.kind === 'refused') shown?.drop();
  else shown?.release();
  // Opened on the answer, not held open while the device may be offline.
  const span = trace.run(() =>
    Telemetry.span('calendar.create_event.answer', { startTime: queuedAt })
  );
  span.setAttr('calendar.create.outcome', answered.kind);
  if (answered.kind === 'refused') {
    if (answered.error.code)
      span.setAttr('calendar.error_code', answered.error.code);
    span.error('Queued calendar event create refused');
  }
  span.end();
  if (answered.kind === 'refused') args.onRefused?.(answered.error);
}

type CreateCallbacks = MutationCallbacks<
  CalendarEventEntity | undefined,
  Error,
  CreateCalendarEventArgs,
  unknown
>;

/**
 * Creates an event on the selected calendar, defaulting to the requester's
 * primary calendar when no `calendarId` is given. The event shows at once
 * under a client id: on the cache, the server echo replaces it; over REST, it
 * takes the provider's id when the provider answers, and the weeks are read
 * again for the provider's copy without holding the create open.
 */
export function useCreateCalendarEventMutation(callbacks?: CreateCallbacks) {
  return useMutation(() => ({
    mutationFn: createCalendarEvent,
    ...withCallbacks<
      CalendarEventEntity | undefined,
      Error,
      CreateCalendarEventArgs
    >(
      {
        onSuccess: (event, args) => {
          if (!event) return;
          analytics.track('calendar_event_created', {
            eventId: event.id,
            attendees: args.attendees?.length ?? 0,
            recurring: (args.recurrenceLines?.length ?? 0) > 0,
            macroCall: args.macroCall === true,
            conference: args.conference != null,
          });
        },
        // The create is done once the provider answers; the week's reread
        // can take seconds and would hold the composer open.
        onSettled: refreshOccurrencesAfterWrite,
      },
      callbacks
    ),
  }));
}
