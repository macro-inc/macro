export function formatVideoTimestamp(totalSeconds: number): string {
  const clamped = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(clamped / 3600);
  const minutes = Math.floor((clamped % 3600) / 60);
  const seconds = clamped % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`;
  }
  return `${minutes}:${String(seconds).padStart(2, '0')}`;
}

/**
 * A length of time in whole minutes, in the locale's shortest units: `30m`,
 * `1h 15m`, `8h` in English, `30 Min.` in German. `long` spells the units
 * out (`1 hour, 15 minutes`) for text a screen reader reads aloud.
 */
export function formatDuration(
  totalMinutes: number,
  locale: string,
  unitDisplay: 'narrow' | 'long' = 'narrow'
): string {
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  const amount = (value: number, unit: 'hour' | 'minute') =>
    new Intl.NumberFormat(locale, {
      style: 'unit',
      unit,
      unitDisplay,
    }).format(value);
  const parts = [
    ...(hours > 0 ? [amount(hours, 'hour')] : []),
    ...(minutes > 0 || hours === 0 ? [amount(minutes, 'minute')] : []),
  ];
  return new Intl.ListFormat(locale, {
    type: 'unit',
    style: unitDisplay,
  }).format(parts);
}
