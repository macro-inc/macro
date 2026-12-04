/** Restrict conferencing links to web URLs before presenting a join action. */
export function safeConferenceUrl(value: string | undefined) {
  if (!value) return undefined;
  try {
    const url = new URL(value);
    return url.protocol === 'https:' || url.protocol === 'http:'
      ? url.toString()
      : undefined;
  } catch {
    return undefined;
  }
}

/** Select the connected account only when joining; keep stored/copied links neutral. */
export function conferenceJoinUrl(value: string, accountEmail?: string) {
  if (!accountEmail?.trim()) return value;
  try {
    const url = new URL(value);
    if (url.protocol !== 'https:' || url.hostname !== 'meet.google.com') {
      return value;
    }
    // Numeric authuser values depend on the browser's Google account order.
    url.searchParams.set('authuser', accountEmail.trim());
    return url.toString();
  } catch {
    return value;
  }
}

/** Only a saved link produces actions; draft choices show an inert host stub. */
export function composerConferenceLink(
  choice: 'none' | 'macro' | 'google_meet' | 'microsoft_teams' | 'existing',
  originalChoice: typeof choice,
  savedUrl?: string
) {
  if (choice === 'none' || choice !== originalChoice) return undefined;
  return safeConferenceUrl(savedUrl) ? savedUrl : undefined;
}

/** A kept link uses its actual host rather than the calendar account's provider. */
export function keptConferenceName(url: string) {
  const safe = safeConferenceUrl(url);
  if (!safe) return undefined;
  const host = new URL(safe).hostname.toLowerCase();
  if (host === 'meet.google.com') return 'Google Meet';
  if (host === 'teams.microsoft.com' || host.endsWith('.teams.microsoft.com'))
    return 'Microsoft Teams';
  if (host === 'zoom.us' || host.endsWith('.zoom.us')) return 'Zoom';
  return host;
}
