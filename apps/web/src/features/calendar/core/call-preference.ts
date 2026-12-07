import type { CalendarCallChoice, CalendarCallKind } from './calendar-call';

/** Preserve intent across accounts without selecting an unsupported call type. */
export function conferenceForAccount(options: {
  current: CalendarCallChoice;
  available: readonly CalendarCallKind[];
  remembered: CalendarCallChoice | undefined;
  initial: boolean;
}): CalendarCallChoice {
  const supported = (choice: CalendarCallChoice | undefined) =>
    choice === 'none' ||
    (choice !== undefined && options.available.includes(choice));
  const fallback = () =>
    supported(options.remembered) ? (options.remembered ?? 'none') : 'none';
  if (options.initial) return fallback();
  if (supported(options.current)) return options.current;
  if (
    options.current === 'google_meet' ||
    options.current === 'microsoft_teams'
  ) {
    const provider = options.available.find((kind) => kind !== 'macro');
    if (provider) return provider;
  }
  return fallback();
}
