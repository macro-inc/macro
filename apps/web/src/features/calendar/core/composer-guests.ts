import type { IUser } from '@core/user';
import type { CalendarAttendee } from '@service-storage/generated/schemas/calendarAttendee';
import {
  type EventEditorGuestOption,
  guestEmail,
  initialGuestOptions,
  type SelectedEventEditorGuest,
} from '../components/composer/event-form-model';

export function composerGuestName(guest: SelectedEventEditorGuest): string {
  return ('name' in guest.data && guest.data.name) || guest.data.email;
}

export function composerGuestKey(guest: SelectedEventEditorGuest): string {
  return `macro|${guestEmail(guest).toLowerCase()}`;
}

export function composerGuestUser(guest: SelectedEventEditorGuest): IUser {
  return {
    id: composerGuestKey(guest),
    email: guestEmail(guest),
    name: composerGuestName(guest),
  };
}

/**
 * The people the composer lists: the chosen guests, then the viewer's own
 * attendee row, which the chosen list leaves out when someone else organizes
 * (a guest can't remove themselves), so the viewer is still listed.
 */
export function shownComposerGuests(
  selected: SelectedEventEditorGuest[],
  attendees: readonly CalendarAttendee[] | undefined,
  options: EventEditorGuestOption[]
): SelectedEventEditorGuest[] {
  const chosen = new Set(
    selected.map((guest) => guestEmail(guest).toLowerCase())
  );
  const viewer = (attendees ?? [])
    .filter(
      (attendee) =>
        attendee.isSelf &&
        !attendee.isOrganizer &&
        !chosen.has(attendee.email.toLowerCase())
    )
    .map((attendee) => attendee.email);
  if (viewer.length === 0) return selected;
  return [...selected, ...initialGuestOptions(viewer.join(', '), options)];
}

/** Whether anyone besides the organizer is invited. */
export function hasComposerGuests(
  guests: SelectedEventEditorGuest[],
  organizerEmail?: string
): boolean {
  const email = organizerEmail?.toLowerCase();
  return guests.some((guest) => guestEmail(guest).toLowerCase() !== email);
}

/** Keep the organizer at the top without adding an unsaved organizer to the attendee list. */
export function orderedComposerGuests(
  guests: SelectedEventEditorGuest[],
  organizerEmail?: string
): SelectedEventEditorGuest[] {
  if (!organizerEmail) return guests;
  const organizer = guests.find(
    (guest) => guestEmail(guest).toLowerCase() === organizerEmail.toLowerCase()
  );
  return organizer
    ? [organizer, ...guests.filter((guest) => guest !== organizer)]
    : guests;
}

export function composerGuestAttendee(
  guest: SelectedEventEditorGuest,
  attendees?: CalendarAttendee[]
): CalendarAttendee | undefined {
  return attendees?.find(
    (attendee) =>
      attendee.email.toLowerCase() === guestEmail(guest).toLowerCase()
  );
}

/**
 * The guests a picker may toggle, and the change that keeps the organizer:
 * the organizer is never unchecked or offered there.
 */
export function organizerKeptGuests(
  guests: SelectedEventEditorGuest[],
  organizerEmail: string | undefined,
  onChange: (guests: SelectedEventEditorGuest[]) => void
) {
  const email = organizerEmail?.toLowerCase();
  const isOrganizer = (guest: SelectedEventEditorGuest) =>
    email !== undefined && guest.data.email.toLowerCase() === email;
  return {
    pickable: guests.filter((guest) => !isOrganizer(guest)),
    change: (picked: SelectedEventEditorGuest[]) =>
      onChange([...guests.filter(isOrganizer), ...picked]),
  };
}
