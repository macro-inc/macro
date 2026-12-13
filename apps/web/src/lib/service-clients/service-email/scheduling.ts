import {
  type AvailableDays,
  type Booking,
  type BookingAttendance,
  type BookingReceipt,
  type BookingRequest,
  type PublicProfile,
  type SchedulingProfile,
  schedulingProfileForSave,
} from '@app/features/scheduling/core/types';
import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { safeFetch } from '@core/util/safeFetch';
import type { Language } from '@service-auth/generated/schemas/language';

const host = `${SERVER_HOSTS['calendar-service']}/scheduling`;
const scope = (teamId?: string) =>
  teamId ? `?teamId=${encodeURIComponent(teamId)}` : '';
const json = (body: unknown) => ({
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify(body),
});

/** Keep auth, retry and conflict handling on the shared fetch path. */
async function settingsError(response: Response) {
  if (response.status !== 400) return;
  const body: unknown = await response.json().catch(() => undefined);
  if (
    !body ||
    typeof body !== 'object' ||
    !('message' in body) ||
    typeof body.message !== 'string' ||
    !body.message.trim()
  )
    return;
  // Older servers included the account address in this message. Fetch errors
  // can reach telemetry, so never pass that address through.
  const video = body.message.endsWith(
    "can't add video meetings. Choose a Macro call or a custom location."
  );
  let rule =
    'rule' in body && typeof body.rule === 'string' ? body.rule : undefined;
  if (!rule && body.message === 'Connect a calendar to create a booking link')
    rule = 'bookingCalendar';
  if (!rule && video) rule = 'videoMeetings';
  return {
    code: 'HTTP_ERROR' as const,
    status: response.status,
    arg: rule,
    message: video
      ? "This account can't add video meetings. Choose a Macro call or a custom location."
      : body.message,
  };
}

export const schedulingClient = {
  settings: (teamId?: string) =>
    fetchWithToken<{ profile: SchedulingProfile }>(
      `${host}/settings${scope(teamId)}`
    ),
  save: (profile: SchedulingProfile, teamId?: string) =>
    fetchWithToken<{ profile: SchedulingProfile }>(
      `${host}/settings${scope(teamId)}`,
      {
        method: 'PUT',
        ...json(schedulingProfileForSave(profile)),
        errorResponseFilter: settingsError,
      }
    ),
  bookings: (teamId?: string, range?: { from: string; to: string }) => {
    const query = new URLSearchParams();
    if (teamId) query.set('teamId', teamId);
    if (range) {
      query.set('from', range.from);
      query.set('to', range.to);
    }
    return fetchWithToken<{ bookings: Booking[] }>(`${host}/bookings?${query}`);
  },
  setAttendance: (id: string, attendance: BookingAttendance) =>
    fetchWithToken<{ booking: Booking }>(
      `${host}/bookings/${encodeURIComponent(id)}/attendance`,
      { method: 'POST', ...json({ attendance }) }
    ),
  manage: (id: string) =>
    fetchWithToken<BookingReceipt>(
      `${host}/bookings/${encodeURIComponent(id)}/manage`
    ),
  approve: (id: string) =>
    fetchWithToken<{ booking: Booking }>(
      `${host}/bookings/${encodeURIComponent(id)}/approve`,
      { method: 'POST' }
    ),
  cancel: (id: string) =>
    fetchWithToken<{ booking: Booking }>(
      `${host}/bookings/${encodeURIComponent(id)}/cancel`,
      { method: 'POST' }
    ),
  profile: (id: string) =>
    safeFetch<{ profile: PublicProfile }>(
      `${host}/public/${encodeURIComponent(id)}`
    ),
  slots: (profileId: string, eventId: string, date: string, timeZone: string) =>
    safeFetch<{ slots: { startsAt: string; endsAt: string }[] }>(
      `${host}/public/${encodeURIComponent(profileId)}/${encodeURIComponent(eventId)}/slots?date=${encodeURIComponent(date)}&timeZone=${encodeURIComponent(timeZone)}`
    ),
  days: (
    profileId: string,
    eventId: string,
    from: string,
    to: string,
    timeZone: string
  ) =>
    safeFetch<AvailableDays>(
      `${host}/public/${encodeURIComponent(profileId)}/${encodeURIComponent(eventId)}/days?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}&timeZone=${encodeURIComponent(timeZone)}`
    ),
  book: (
    profileId: string,
    eventId: string,
    request: BookingRequest,
    language: Language
  ) =>
    safeFetch<BookingReceipt>(
      `${host}/public/${encodeURIComponent(profileId)}/${encodeURIComponent(eventId)}/book`,
      { method: 'POST', ...json({ ...request, language }) }
    ),
  receipt: (id: string, token: string) =>
    safeFetch<BookingReceipt>(
      `${host}/public/bookings/${encodeURIComponent(id)}`,
      { headers: { Authorization: `Bearer ${token}` } }
    ),
  replacementSlots: (
    id: string,
    token: string,
    date: string,
    timeZone: string
  ) =>
    safeFetch<{ slots: { startsAt: string; endsAt: string }[] }>(
      `${host}/public/bookings/${encodeURIComponent(id)}/slots?date=${encodeURIComponent(date)}&timeZone=${encodeURIComponent(timeZone)}`,
      { headers: { Authorization: `Bearer ${token}` } }
    ),
  reschedule: (
    id: string,
    token: string,
    startsAt: string,
    language: Language
  ) =>
    safeFetch<BookingReceipt>(
      `${host}/public/bookings/${encodeURIComponent(id)}/reschedule`,
      { method: 'POST', ...json({ token, startsAt, language }) }
    ),
  cancelPublic: (id: string, token: string) =>
    safeFetch<{ booking: Booking }>(
      `${host}/public/bookings/${encodeURIComponent(id)}/cancel`,
      { method: 'POST', ...json({ token }) }
    ),
};
