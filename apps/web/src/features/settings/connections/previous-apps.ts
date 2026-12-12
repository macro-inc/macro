import type { PreviousApp } from '@queries/connectors';

/**
 * Apps whose replacement in Macro is its own email and calendar sync, not a
 * connection: Settings → Email is where they are set up.
 */
const SET_UP_IN_EMAIL: ReadonlySet<string> = new Set([
  'gmail',
  'google_calendar',
  'microsoft_outlook',
  'microsoft_outlook_calendar',
]);

/** Whether `slug` is set up in Settings → Email rather than connected. */
export function setUpInEmail(slug: string): boolean {
  return SET_UP_IN_EMAIL.has(slug);
}

/**
 * The previous apps as the card lists them: those that can be connected
 * again first, then those Macro no longer offers, each by name as the
 * server sent them.
 */
export function previousAppGroups(apps: readonly PreviousApp[]): {
  reconnect: PreviousApp[];
  unavailable: PreviousApp[];
} {
  return {
    reconnect: apps.filter((app) => app.connectable),
    unavailable: apps.filter((app) => !app.connectable),
  };
}
