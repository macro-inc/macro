/**
 * @vitest-environment jsdom
 */

import {
  type CalendarEvent,
  DEFAULT_GUEST_POLICY,
  NO_VIEWER_CAPABILITIES,
} from '@app/features/calendar/types';
import { err, ok } from 'neverthrow';
import { describe, expect, it, vi } from 'vitest';
import { forwardEventEmail } from './use-forward-event-email';
import { openEventEmail } from './use-open-event-email';

const linkedCopy: CalendarEvent = {
  id: '["event","occurrence"]',
  eventId: 'event',
  occurrenceKey: 'occurrence',
  isCancelled: false,
  isReadOnly: false,
  guestPolicy: DEFAULT_GUEST_POLICY,
  viewerCan: { ...NO_VIEWER_CAPABILITIES, rsvp: true },
  attendees: [
    {
      email: 'linked@example.com',
      displayName: 'Linked Account',
      isOptional: false,
      isOrganizer: false,
      isSelf: true,
      responseStatus: 'accepted',
    },
    {
      email: 'organizer@example.com',
      displayName: 'Organizer',
      isOptional: false,
      isOrganizer: true,
      isSelf: false,
      responseStatus: 'accepted',
    },
  ],
  recurrenceLines: [],
  sourceCalendarIds: ['linked-cal'],
  title: 'Design review',
  start: '2026-10-23T14:00:00.000Z',
  end: '2026-10-23T15:00:00.000Z',
  allDay: false,
  calendar: {
    id: 'linked-cal',
    name: 'Linked Account',
    color: 'teal',
    emailAddress: 'linked@example.com',
    emailLinkId: 'linked-link-id',
  },
  visibleCalendars: [],
};

describe('forwardEventEmail', () => {
  it('closes the details and opens an unaddressed email from the copy’s linked inbox with the event file attached', async () => {
    const ics = new Blob(['BEGIN:VCALENDAR'], { type: 'text/calendar' });
    const openWithSplit = vi.fn();
    const fetchIcs = vi.fn().mockResolvedValue(ok(ics));
    const closeDetails = vi.fn();

    await forwardEventEmail(
      { openWithSplit, fetchIcs, onFailure: vi.fn() },
      linkedCopy,
      {
        timeFormat: '12-hour',
        closeDetails,
      }
    );

    expect(closeDetails).toHaveBeenCalledOnce();
    expect(fetchIcs).toHaveBeenCalledWith('event');
    expect(openWithSplit).toHaveBeenCalledOnce();
    const [content, options] = openWithSplit.mock.calls[0];
    expect(options).toEqual({ preferNewSplit: true, allowDuplicate: true });
    expect(content.params.initialInboxId).toBe('linked-link-id');
    expect(content.params.initialTo).toBeUndefined();
    expect(content.params.initialSubject).toBe('Design review');
    expect(content.params.initialBodyText).toMatch(/^Design review\nWhen: /);
    const [file] = content.params.initialAttachments;
    expect(file.name).toBe('Design review.ics');
    expect(file.type).toBe('text/calendar');
    expect(file.size).toBe(ics.size);
  });

  it('opens no composer and reports failure when the event file cannot be fetched', async () => {
    const openWithSplit = vi.fn();
    const onFailure = vi.fn();
    const fetchIcs = vi.fn().mockResolvedValue(err([{ code: 'NOT_FOUND' }]));

    await forwardEventEmail(
      { openWithSplit, fetchIcs, onFailure },
      linkedCopy,
      {
        timeFormat: '12-hour',
        closeDetails: vi.fn(),
      }
    );

    expect(onFailure).toHaveBeenCalledWith('Failed to forward event');
    expect(openWithSplit).not.toHaveBeenCalled();
  });
});

describe('openEventEmail', () => {
  it('drafts Email guests from the open linked copy’s inbox without adding the primary account', () => {
    const openWithSplit = vi.fn();

    openEventEmail(openWithSplit, linkedCopy);

    expect(openWithSplit).toHaveBeenCalledOnce();
    const [content, options] = openWithSplit.mock.calls[0];
    expect(options).toEqual({ preferNewSplit: true, allowDuplicate: true });
    expect(content).toEqual({
      type: 'component',
      id: 'email-compose',
      params: {
        initialInboxId: 'linked-link-id',
        initialTo: ['organizer@example.com'],
        initialSubject: 'Design review',
      },
      preserveParams: true,
    });
  });
});
