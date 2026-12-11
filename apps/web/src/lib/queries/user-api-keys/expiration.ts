const MS_PER_DAY = 24 * 60 * 60 * 1000;

export type UserApiKeyExpirationPreset =
  | 'none'
  | '7d'
  | '30d'
  | '90d'
  | '365d'
  | 'custom';

export interface UserApiKeyExpirationOption {
  id: UserApiKeyExpirationPreset;
  name: string;
  days?: number;
}

export const USER_API_KEY_EXPIRATION_OPTIONS: readonly UserApiKeyExpirationOption[] =
  [
    { id: 'none', name: 'No expiration' },
    { id: '7d', name: '7 days', days: 7 },
    { id: '30d', name: '30 days', days: 30 },
    { id: '90d', name: '90 days', days: 90 },
    { id: '365d', name: '1 year', days: 365 },
    { id: 'custom', name: 'Custom date' },
  ];

export type ResolvedUserApiKeyExpiration =
  | { ok: true; expiresAt: string | null }
  | { ok: false; error: string };

const PRESET_DAYS: Record<
  Exclude<UserApiKeyExpirationPreset, 'none' | 'custom'>,
  number
> = {
  '7d': 7,
  '30d': 30,
  '90d': 90,
  '365d': 365,
};

const DATE_INPUT_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

function pad2(n: number): string {
  return String(n).padStart(2, '0');
}

/** Format a local Date as `YYYY-MM-DD` for an `<input type="date">`. */
export function formatLocalDateInput(date: Date): string {
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

/** Tomorrow in local calendar time, formatted as `YYYY-MM-DD`. */
export function minCustomExpirationDate(now: Date = new Date()): string {
  const tomorrow = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate() + 1
  );
  return formatLocalDateInput(tomorrow);
}

/**
 * Resolve the chosen expiration preset or custom `YYYY-MM-DD` date into an
 * ISO-8601 UTC timestamp (or `null` for no expiration).
 *
 * Custom dates expire at 23:59:59 local time on the chosen calendar day and
 * must be strictly after today's local calendar date (matching `min` = tomorrow)
 * and strictly after `now`.
 */
export function resolveUserApiKeyExpiration(
  preset: UserApiKeyExpirationPreset,
  customDate: string,
  now: Date = new Date()
): ResolvedUserApiKeyExpiration {
  if (preset === 'none') {
    return { ok: true, expiresAt: null };
  }

  if (preset !== 'custom') {
    const days = PRESET_DAYS[preset];
    const target = new Date(now.getTime() + days * MS_PER_DAY);
    return { ok: true, expiresAt: target.toISOString() };
  }

  const trimmed = customDate.trim();
  if (trimmed.length === 0) {
    return { ok: false, error: 'Choose an expiration date' };
  }

  const match = DATE_INPUT_RE.exec(trimmed);
  if (!match) {
    return { ok: false, error: 'Enter a valid expiration date' };
  }

  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const endOfLocalDay = new Date(year, month - 1, day, 23, 59, 59, 0);

  if (
    Number.isNaN(endOfLocalDay.getTime()) ||
    endOfLocalDay.getFullYear() !== year ||
    endOfLocalDay.getMonth() !== month - 1 ||
    endOfLocalDay.getDate() !== day
  ) {
    return { ok: false, error: 'Enter a valid expiration date' };
  }

  const today = formatLocalDateInput(now);
  if (trimmed <= today || endOfLocalDay.getTime() <= now.getTime()) {
    return { ok: false, error: 'Expiration date must be in the future' };
  }

  return { ok: true, expiresAt: endOfLocalDay.toISOString() };
}

/** True when `expiresAt` is set and at or before `now`. */
export function isUserApiKeyExpired(
  expiresAt: string | null | undefined,
  now: Date = new Date()
): boolean {
  if (!expiresAt) return false;
  const timestamp = Date.parse(expiresAt);
  if (Number.isNaN(timestamp)) return false;
  return timestamp <= now.getTime();
}

/** Format an ISO expiration timestamp as a short human-readable date (e.g. `Jan 8, 2027`). */
export function formatUserApiKeyExpirationDate(
  expiresAt: string,
  locale?: string
): string {
  const date = new Date(expiresAt);
  if (Number.isNaN(date.getTime())) return expiresAt;
  return new Intl.DateTimeFormat(locale, {
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  }).format(date);
}
