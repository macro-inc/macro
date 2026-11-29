import {
  groupHomeEntitiesByDate,
  homeGroupTimestamp,
  mergeHomeEntities,
} from '@app/features/home/queries/home-results';
import type { EntityData } from '@entity';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { graphqlSoupEntity } from './graphql/soup-entity';
import {
  clearNotifiedFloors,
  raiseNotifiedFloor,
} from './normalized-cache/notified-floor';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: {},
  itemToSafeName: vi.fn(),
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

const fridayReminder = '2026-09-18T13:50:00Z';
const recentSync = '2026-09-20T17:40:00Z';
const now = new Date('2026-09-20T18:00:00Z');
const context = {
  tab: 'signal' as const,
  capabilities: {
    calendar: true,
    foreignEntities: false,
    notifiedSort: false,
    reminders: false,
    snippets: false,
  },
};

type Reminder = {
  createdAt: string;
  state?: 'UNSEEN' | 'SEEN' | 'DONE';
};

function reminder({ createdAt, state = 'UNSEEN' }: Reminder) {
  return {
    __typename: 'GraphqlNotification',
    id: `reminder-${createdAt}`,
    eventType: 'calendar_event_reminder',
    entityType: 'CALENDAR_EVENT',
    targetEntityType: 'CALENDAR_EVENT',
    entityId: 'event',
    sent: true,
    state,
    createdAt,
    viewedAt: null,
    updatedAt: recentSync,
    senderId: null,
    metadata: {
      __typename: 'GraphqlCalendarEventReminderMetadata',
      calendarEventReminderEventId: 'event',
      calendarEventReminderOccurrenceKey: '2026-09-18T14:00:00Z',
      calendarEventReminderTitle: 'Friday deployment',
      calendarEventReminderStartsAt: '2026-09-18T14:00:00Z',
      calendarEventReminderEndsAt: null,
      calendarEventReminderStartDate: null,
      calendarEventReminderTimeZone: null,
      calendarEventReminderMinutesBefore: 10,
    },
  };
}

function calendarRecord(
  reminders: Reminder[] = [{ createdAt: fridayReminder }],
  startsAt = '2026-09-18T14:00:00Z'
): GraphqlSoupItem {
  return {
    __typename: 'GraphqlSoupCalendarEvent',
    id: 'event',
    entityType: 'CALENDAR_EVENT',
    displayName: null,
    isFavorited: false,
    frecencyScore: 0,
    calendarEventTitle: 'Friday deployment',
    calendarEventStatus: 'confirmed',
    ownerId: 'macro|owner@example.com',
    time: { kind: 'timed', startsAt, endsAt: '2026-09-18T15:00:00Z' },
    conferenceUrl: null,
    isReadOnly: false,
    createdAt: '2026-09-01T12:00:00Z',
    updatedAt: recentSync,
    properties: [],
    notifications: reminders.map(reminder),
  } as unknown as GraphqlSoupItem;
}

function calendarEntity(
  record = calendarRecord(),
  stamps?: { touchedAt?: string; notifiedAt?: string }
): EntityData {
  const entity = graphqlSoupEntity(record, { stamps });
  if (!entity) throw new Error('a calendar event maps');
  return entity;
}

afterEach(clearNotifiedFloors);

describe('calendar reminder dates in Home', () => {
  it('keeps a cold Friday reminder out of Last hour after a recent calendar sync', () => {
    // Mapped GraphQL data carries notifications but no notified_at while
    // the server's notification sort is disabled.
    const entity = calendarEntity();
    const rows = mergeHomeEntities([entity], [], context);
    expect(rows[0].sortTs).toBe(fridayReminder);
    expect(groupHomeEntitiesByDate(rows, now)[0].label).toBe('Last 7 days');
    expect(entity.updatedAt).toBe(recentSync);
  });

  it('uses the latest reminder delivery regardless of array order or read/done state', () => {
    const latest = '2026-09-19T13:50:00Z';
    // The canonical master start can predate a recurring occurrence.
    const record = calendarRecord(
      [
        { createdAt: latest, state: 'DONE' },
        { createdAt: fridayReminder, state: 'SEEN' },
        { createdAt: 'invalid date' },
      ],
      '2026-09-01T14:00:00Z'
    );
    expect(calendarEntity(record).notifiedAt).toBe(latest);
  });

  it('preserves explicit server notification ordering and newer live notifications', () => {
    const notifiedAt = '2026-09-17T12:00:00Z';
    expect(calendarEntity(calendarRecord(), { notifiedAt }).notifiedAt).toBe(
      notifiedAt
    );
    raiseNotifiedFloor('event', recentSync);
    expect(calendarEntity(calendarRecord(), { notifiedAt }).notifiedAt).toBe(
      recentSync
    );
  });

  it('keeps content recency when no reminder timestamp is available', () => {
    const entity = calendarEntity(calendarRecord([]));
    expect(entity.notifiedAt).toBeUndefined();
    expect(homeGroupTimestamp(entity, context)).toBe(recentSync);
  });

  it('preserves own-activity ordering', () => {
    const entity = calendarEntity(calendarRecord(), { touchedAt: recentSync });
    expect(mergeHomeEntities([entity], [entity], context)[0].sortTs).toBe(
      recentSync
    );
  });
});
