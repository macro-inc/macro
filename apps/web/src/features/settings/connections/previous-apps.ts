import type { PreviousApp } from '@queries/connectors';

/**
 * The previous apps card on Settings → Integrations as a settings target:
 * the reconnect notice elsewhere opens it, expanded, on its first action.
 */
export const PREVIOUS_APPS_TARGET = 'previous-apps';

/** The native mail provider whose sync replaces each email or calendar app. */
const EMAIL_APPS: ReadonlyMap<string, 'GMAIL' | 'OUTLOOK'> = new Map([
  ['gmail', 'GMAIL'],
  ['google_calendar', 'GMAIL'],
  ['microsoft_outlook', 'OUTLOOK'],
  ['microsoft_outlook_calendar', 'OUTLOOK'],
]);

/** Whether `slug` is set up in Settings → Email rather than connected. */
export function setUpInEmail(slug: string): boolean {
  return EMAIL_APPS.has(slug);
}

/**
 * The previous apps as the card lists them, each by name as the server sent
 * them:
 * - `reauth`: those the user can connect again now (what the card counts);
 * - `email`: email and calendar apps, which Macro's own sync replaces, left
 *   out when the user already syncs that provider's mail;
 * - `unavailable`: those Macro no longer offers.
 */
export function previousAppRows(
  apps: readonly PreviousApp[],
  linkedEmail: ReadonlySet<string>
): {
  reauth: PreviousApp[];
  email: PreviousApp[];
  unavailable: PreviousApp[];
} {
  const email = apps.filter((app) => {
    const provider = EMAIL_APPS.get(app.slug);
    return provider !== undefined && !linkedEmail.has(provider);
  });
  const others = apps.filter((app) => !setUpInEmail(app.slug));
  return {
    reauth: others.filter((app) => app.connectable),
    email,
    unavailable: others.filter((app) => !app.connectable),
  };
}

/** Whether the card has anything left for the user to do. */
export function previousAppsActionable(rows: {
  reauth: readonly PreviousApp[];
  email: readonly PreviousApp[];
}): boolean {
  return rows.reauth.length > 0 || rows.email.length > 0;
}
