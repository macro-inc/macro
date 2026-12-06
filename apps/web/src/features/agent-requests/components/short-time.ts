import { formatLocale } from '@app/lib/i18n';

/** Short enough for a phone's one line: the time today, the day before. */
export function shortTime(value: string | null): string {
  if (!value) return '';
  const at = new Date(value);
  const today = new Date().toDateString() === at.toDateString();
  return new Intl.DateTimeFormat(
    formatLocale(),
    today
      ? { hour: 'numeric', minute: '2-digit' }
      : { month: 'short', day: 'numeric' }
  ).format(at);
}
