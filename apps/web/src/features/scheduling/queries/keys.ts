import { createQueryKeys } from '@lukemorales/query-key-factory';
export const schedulingKeys = createQueryKeys('scheduling', {
  replacementSlots: (
    id: string,
    token: string,
    date: string,
    timeZone: string
  ) => [id, token, date, timeZone],
  receipt: (id: string, token: string) => [id, token],
  settings: (scope: string) => [scope],
  defaultLink: (user: string) => [user],
  bookings: (scope: string, from: string, to: string) => [scope, from, to],
  insights: (scope: string, from: string, to: string) => [scope, from, to],
  publicProfile: (id: string) => [id],
  days: (
    profile: string,
    event: string,
    from: string,
    to: string,
    timeZone: string
  ) => [profile, event, from, to, timeZone],
  slots: (profile: string, event: string, date: string) => [
    profile,
    event,
    date,
  ],
});
