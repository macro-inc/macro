/**
 * The minutes a stopped timer that ran `seconds` logs, rounded as the server
 * rounds them: 0 under half a minute, when the stop saves nothing.
 */
export function loggedMinutes(seconds: number): number {
  return Math.floor((Math.max(0, Math.floor(seconds)) + 30) / 60);
}

/** Whole seconds a timer started at `startedAt` has run at `nowMs`. */
export function elapsedSeconds(startedAt: string, nowMs: number): number {
  return Math.max(0, Math.floor((nowMs - Date.parse(startedAt)) / 1000));
}

/**
 * How far the server's clock is ahead of this device's, in milliseconds,
 * from the server's time in a reply and this device's time when the server
 * read it, `readAtMs`.
 */
export function serverOffset(serverNow: string, readAtMs: number): number {
  const server = Date.parse(serverNow);
  return Number.isNaN(server) ? 0 : server - readAtMs;
}

function twoDigits(value: number): string {
  return String(value).padStart(2, '0');
}

/** A running count with hours: `0:42:10`. */
export function formatClock(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  return `${hours}:${twoDigits(minutes)}:${twoDigits(seconds % 60)}`;
}

/** A running count for tight spaces: `42:10` under an hour, `1:42:10` from one. */
export function formatCompactClock(seconds: number): string {
  if (seconds >= 3600) return formatClock(seconds);
  return `${Math.floor(seconds / 60)}:${twoDigits(seconds % 60)}`;
}
