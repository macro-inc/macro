/**
 * When a failed mailbox setup is tried again, from now, in the interface
 * language: "in 5 minutes", "in 2 hours", "now" once it is due.
 */
export function retryWhen(retryAt: string, now: Date, locale: string): string {
  const format = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
  const seconds = Math.round((Date.parse(retryAt) - now.getTime()) / 1000);
  if (!Number.isFinite(seconds) || seconds <= 0)
    return format.format(0, 'second');
  if (seconds < 60) return format.format(seconds, 'second');
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return format.format(minutes, 'minute');
  const hours = Math.round(minutes / 60);
  if (hours < 24) return format.format(hours, 'hour');
  return format.format(Math.round(hours / 24), 'day');
}
