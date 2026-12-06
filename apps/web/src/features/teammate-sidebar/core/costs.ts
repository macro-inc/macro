/** `YYYY-MM` of the UTC month `now` falls in, as the costs route reads it. */
export function currentCostMonth(now: Date): string {
  const month = String(now.getUTCMonth() + 1).padStart(2, '0');
  return `${now.getUTCFullYear()}-${month}`;
}

/** The month's days up to and including today (UTC); later days have no cost yet. */
export function daysSoFar<Day extends { date: string }>(
  days: readonly Day[],
  now: Date
): Day[] {
  const today = now.toISOString().slice(0, 10);
  return days.filter((day) => day.date <= today);
}

/** Cents as dollars in the viewer's locale: `$21.54`. */
export function formatCents(cents: number, locale: string): string {
  return new Intl.NumberFormat(locale, {
    style: 'currency',
    currency: 'USD',
  }).format(cents / 100);
}
