import {
  AsYouType,
  type CountryCode,
  type Examples,
  getCountries,
  getCountryCallingCode,
  getExampleNumber,
  isSupportedCountry,
  parsePhoneNumberFromString,
  validatePhoneNumberLength,
} from 'libphonenumber-js/min';
import metadata from 'libphonenumber-js/min/metadata';

export type PhoneCountryCode = CountryCode;

export type PhoneCountryOption = {
  country: PhoneCountryCode;
  name: string;
  callingCode: string;
  dialCode: string;
};

export const FALLBACK_PHONE_COUNTRY: PhoneCountryCode = 'US';

/** Characters accepted by the server's E.164 phone parser, with an optional leading `+`. */
const PHONE_INPUT_CHARS = /^\+?[0-9\s\u00a0.()-]*$/;

/** Characters the phone field drops as they are typed or pasted. */
const NON_PHONE_CHARS = /[^0-9+\s\u00a0.()-]/g;

/** Matches a leading international `00` prefix followed by a non-zero digit. */
const LEADING_DOUBLE_ZERO = /^00[\s\u00a0.()-]*[1-9]/;

/** E.164 length bounds enforced by `crates/types/primitives/phone_number`. */
const MIN_E164_DIGITS = 7;
const MAX_E164_DIGITS = 15;

/**
 * Resolves the default phone country from BCP 47 locale tags (e.g.
 * `navigator.languages`), picking the first tag that explicitly names a
 * supported region. Falls back to `US` when no locale names a region.
 */
export function defaultPhoneCountry(
  locales?: readonly string[] | string
): PhoneCountryCode {
  const tags =
    typeof locales === 'string'
      ? [locales]
      : locales && locales.length > 0
        ? locales
        : [];

  for (const rawTag of tags) {
    const normalized = rawTag.trim().replace(/_/g, '-');
    if (!normalized) continue;

    try {
      const region = new Intl.Locale(normalized).region?.toUpperCase();
      if (region && isSupportedCountry(region)) return region;
    } catch {
      // Ignore malformed locale tags and continue to the next candidate.
    }
  }

  return FALLBACK_PHONE_COUNTRY;
}

export function phoneCallingCode(country: PhoneCountryCode): string {
  return getCountryCallingCode(country);
}

export function phoneDialCode(country: PhoneCountryCode): string {
  return `+${getCountryCallingCode(country)}`;
}

/**
 * Resolves a calling code to its primary country (e.g. `1` -> `US`, `44` -> `GB`),
 * keeping `preferred` when it already shares that calling code. Returns
 * `undefined` for non-geographic calling codes (such as `+800`).
 */
function primaryCountryForCallingCode(
  callingCode: string,
  preferred?: PhoneCountryCode
): PhoneCountryCode | undefined {
  const countries = metadata.country_calling_codes[callingCode];
  if (!countries || countries.length === 0) return undefined;
  if (preferred && countries.includes(preferred)) return preferred;
  return countries[0];
}

function isPrimaryCountryForCallingCode(
  country: PhoneCountryCode,
  callingCode: string
): boolean {
  return metadata.country_calling_codes[callingCode]?.[0] === country;
}

function createRegionDisplayNames(locale: string): Intl.DisplayNames {
  try {
    return new Intl.DisplayNames([locale], { type: 'region' });
  } catch {
    return new Intl.DisplayNames(['en'], { type: 'region' });
  }
}

function createCollator(locale: string): Intl.Collator {
  try {
    return new Intl.Collator(locale, { sensitivity: 'base' });
  } catch {
    return new Intl.Collator('en', { sensitivity: 'base' });
  }
}

/**
 * Returns every supported country with its localized display name from
 * `Intl.DisplayNames` in `locale`, sorted alphabetically for that locale.
 */
export function getPhoneCountries(locale: string): PhoneCountryOption[] {
  const displayNames = createRegionDisplayNames(locale);
  const collator = createCollator(locale);

  return getCountries()
    .map((country) => {
      const callingCode = getCountryCallingCode(country);
      return {
        country,
        name: displayNames.of(country) ?? country,
        callingCode,
        dialCode: `+${callingCode}`,
      };
    })
    .sort((a, b) => collator.compare(a.name, b.name));
}

function foldSearchText(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '');
}

function matchRank(
  option: PhoneCountryOption,
  query: string,
  compactQuery: string,
  digitsQuery: string,
  startsWithPlus: boolean
): number | undefined {
  const name = foldSearchText(option.name);
  const code = option.country.toLowerCase();

  if (code === query) return 0;

  if (
    (startsWithPlus && option.dialCode === compactQuery) ||
    (!startsWithPlus &&
      digitsQuery === compactQuery &&
      option.callingCode === compactQuery)
  ) {
    return isPrimaryCountryForCallingCode(option.country, option.callingCode)
      ? 1
      : 2;
  }

  if (name.startsWith(query)) return 3;

  if (name.split(/[\s\-(),.'’]+/).some((word) => word.startsWith(query))) {
    return 4;
  }

  if (
    name.includes(query) ||
    (startsWithPlus && option.dialCode.startsWith(compactQuery)) ||
    (!startsWithPlus &&
      digitsQuery.length > 0 &&
      digitsQuery === compactQuery &&
      option.callingCode.startsWith(digitsQuery))
  ) {
    return 5;
  }

  return undefined;
}

/**
 * Filters countries by localized name, ISO region code, or dialing code
 * (with or without `+`), keeping primary countries ahead of shared-code
 * territories when searching by dialing code.
 */
export function filterPhoneCountries(
  countries: readonly PhoneCountryOption[],
  rawQuery: string
): PhoneCountryOption[] {
  const query = foldSearchText(rawQuery);
  if (!query) return [...countries];

  const compactQuery = query.replace(/\s+/g, '');
  const startsWithPlus = compactQuery.startsWith('+');
  const digitsQuery = compactQuery.replace(/\D/g, '');
  const ranked: Array<{ option: PhoneCountryOption; rank: number }> = [];

  for (const option of countries) {
    const rank = matchRank(
      option,
      query,
      compactQuery,
      digitsQuery,
      startsWithPlus
    );
    if (rank !== undefined) ranked.push({ option, rank });
  }

  ranked.sort((a, b) => a.rank - b.rank);
  return ranked.map((entry) => entry.option);
}

function extractDigits(text: string): string {
  return text.replace(/\D/g, '');
}

/** Drops letters and symbols, and every `+` but a leading one. */
function keepPhoneCharacters(text: string): string {
  const kept = text.replace(NON_PHONE_CHARS, '');
  const plus = /^[\s\u00a0]*\+/.exec(kept)?.[0] ?? '';
  return plus + kept.slice(plus.length).replace(/\+/g, '');
}

/** Whether `nationalDigits` are more digits than any `country` number has. */
function isTooLongForCountry(
  nationalDigits: string,
  country: PhoneCountryCode
): boolean {
  const international = `+${getCountryCallingCode(country)}${nationalDigits}`;
  return validatePhoneNumberLength(international, country) === 'TOO_LONG';
}

/** The longest start of `nationalDigits` that a `country` number can have. */
function capPhoneDigits(
  nationalDigits: string,
  country: PhoneCountryCode
): string {
  let capped = nationalDigits;
  while (capped && isTooLongForCountry(capped, country)) {
    capped = capped.slice(0, -1);
  }
  return capped;
}

/**
 * Formats national digits for `country` as the user types.
 *
 * Countries with a trunk prefix (such as UK `0` or DE `0`) only format inside
 * `AsYouType(country)` when the trunk prefix is present; when the user omits
 * it because the country picker already shows the calling code, fall back to
 * international grouping with the calling code stripped.
 */
export function formatLocalPhoneDigits(
  digits: string,
  country: PhoneCountryCode
): string {
  if (!digits) return '';

  const ayt = new AsYouType(country);
  const national = ayt.input(digits);
  const prefix = `+${getCountryCallingCode(country)}`;
  const strippedCallingCode = Boolean(ayt.getCallingCode());

  // `AsYouType(country)` strips a leading trunk prefix even when `digits` is
  // already a valid trunk-free national number (for example Russian `843…`
  // under `+7` or Belarus `801…` under `+375`, where `8` is also the trunk
  // prefix). Reject that alongside bare calling-code strips (e.g. `4930…`
  // under `DE`) and group via `+<callingCode><digits>` instead.
  let strippedTrunkPrefix = false;
  const aytNational = ayt.getNumber()?.nationalNumber;
  if (
    !strippedCallingCode &&
    aytNational !== undefined &&
    aytNational !== digits
  ) {
    const parsed = parsePhoneNumberFromString(`${prefix}${digits}`, country);
    strippedTrunkPrefix =
      parsed !== undefined &&
      parsed.isValid() &&
      parsed.nationalNumber === digits;
  }

  if (national !== digits && !strippedCallingCode && !strippedTrunkPrefix) {
    return national;
  }

  const international = new AsYouType().input(`${prefix}${digits}`);
  if (international.startsWith(`${prefix} `)) {
    return international.slice(prefix.length + 1);
  }

  return strippedCallingCode || strippedTrunkPrefix ? digits : national;
}

/**
 * Chooses the cleanest editable national format for `parsed` that still
 * round-trips back to `parsed.number` under `country`, falling back to
 * `formatNational()` or the original `fallback` string if needed.
 */
function formatEditableNational(
  parsed: NonNullable<ReturnType<typeof parsePhoneNumberFromString>>,
  country: PhoneCountryCode,
  fallback: string
): string {
  const withoutTrunk = formatLocalPhoneDigits(parsed.nationalNumber, country);
  if (toE164PhoneNumber(withoutTrunk, country) === parsed.number) {
    return withoutTrunk;
  }

  const withTrunk = parsed.formatNational();
  if (toE164PhoneNumber(withTrunk, country) === parsed.number) {
    return withTrunk;
  }

  return fallback;
}

/**
 * Formats a saved E.164 phone number for read-only display in international
 * form (e.g. `+1 415 555 0199`). Falls back to `fallback` (or the trimmed
 * input) when `phone` does not match a recognized calling code or when
 * parsing would rewrite stored digits (such as a stray trunk prefix).
 */
export function formatPhoneForDisplay(
  phone: string,
  fallback?: string
): string {
  const trimmed = phone.trim();
  if (!trimmed) return fallback ?? '';

  const parsed = parsePhoneNumberFromString(trimmed);
  if (parsed && !parsed.ext && parsed.number === trimmed) {
    return parsed.formatInternational();
  }

  return fallback || trimmed;
}

/**
 * Splits a saved E.164 phone number into its picker country and formatted
 * national input for editing.
 */
export function parseExistingPhone(
  value: string,
  fallbackCountry: PhoneCountryCode
): { country: PhoneCountryCode; national: string } {
  const trimmed = value.trim();
  if (!trimmed) return { country: fallbackCountry, national: '' };

  const parsed = parsePhoneNumberFromString(trimmed);
  if (!parsed) return { country: fallbackCountry, national: trimmed };

  const country =
    parsed.country ??
    primaryCountryForCallingCode(parsed.countryCallingCode, fallbackCountry);
  if (!country) return { country: fallbackCountry, national: trimmed };

  return {
    country,
    national: formatEditableNational(parsed, country, trimmed),
  };
}

export type PhoneInputResult = {
  country: PhoneCountryCode;
  value: string;
  switchedCountry: boolean;
  strippedPrefix: boolean;
};

/**
 * Formats user typing or pasting into the phone input.
 *
 * - A leading `+` or `00` with a recognized geographic calling code switches
 *   the picker to that country and leaves the remaining national digits
 *   formatted in the field.
 * - Non-geographic international codes (such as `+800`) stay unstripped so
 *   the number is never rewritten to another country.
 * - Backspacing a trailing formatting character (such as `)` in `(415)`) drops
 *   the preceding digit instead of trapping the cursor.
 * - Letters, symbols and a `+` after the start are dropped.
 * - Digits past the country's longest number are dropped when typed or pasted
 *   at the end (`caret` is where the caret sits in `rawInput`, `null` for the
 *   end), and refused with `previousValue` kept when inserted before it.
 */
export function applyPhoneInput(
  rawInput: string,
  currentCountry: PhoneCountryCode,
  previousValue = '',
  caret: number | null = null
): PhoneInputResult {
  const typed = keepPhoneCharacters(rawInput);
  const trimmed = typed.trimStart();
  if (!trimmed) {
    return {
      country: currentCountry,
      value: '',
      switchedCountry: false,
      strippedPrefix: false,
    };
  }

  // Handle `+` or `00` international prefixes (typing or pasting).
  if (trimmed.startsWith('+') || LEADING_DOUBLE_ZERO.test(trimmed)) {
    const international = trimmed.startsWith('+')
      ? trimmed
      : `+${trimmed.slice(2)}`;
    const ayt = new AsYouType();
    ayt.input(international);
    const callingCode = ayt.getCallingCode();

    if (callingCode) {
      const nextCountry =
        ayt.getCountry() ??
        primaryCountryForCallingCode(callingCode, currentCountry);
      if (nextCountry) {
        const parsed = ayt.getNumber();
        const remaining =
          parsed !== undefined
            ? parsed.nationalNumber
            : extractDigits(international).slice(callingCode.length);
        let formatted: string;
        if (isTooLongForCountry(remaining, nextCountry)) {
          formatted = formatLocalPhoneDigits(
            capPhoneDigits(remaining, nextCountry),
            nextCountry
          );
        } else if (parsed?.isPossible()) {
          formatted = formatEditableNational(
            parsed,
            nextCountry,
            international
          );
        } else {
          formatted = formatLocalPhoneDigits(remaining, nextCountry);
        }

        return {
          country: nextCountry,
          value: formatted,
          switchedCountry: nextCountry !== currentCountry,
          strippedPrefix: true,
        };
      }
    }

    // Still typing an international prefix (e.g. `+`, `+4`, `004`) or a
    // non-geographic code (e.g. `+800`); keep it unformatted.
    return {
      country: currentCountry,
      value: trimmed,
      switchedCountry: false,
      strippedPrefix: false,
    };
  }

  // Preserve an in-progress `00` international exit prefix before digits arrive.
  if (trimmed.startsWith('00')) {
    return {
      country: currentCountry,
      value: trimmed,
      switchedCountry: false,
      strippedPrefix: false,
    };
  }

  let digits = extractDigits(trimmed);
  const previousDigits = extractDigits(previousValue);

  if (
    previousValue &&
    typed.length < previousValue.length &&
    digits === previousDigits
  ) {
    if (previousValue.startsWith(typed)) {
      const reduced = digits.slice(0, -1);
      return {
        country: currentCountry,
        value: formatLocalPhoneDigits(reduced, currentCountry),
        switchedCountry: false,
        strippedPrefix: false,
      };
    }
    return {
      country: currentCountry,
      value: typed,
      switchedCountry: false,
      strippedPrefix: false,
    };
  }

  if (isTooLongForCountry(digits, currentCountry)) {
    const typedAtEnd = caret === null || !/\d/.test(rawInput.slice(caret));
    if (!typedAtEnd) {
      return {
        country: currentCountry,
        value: previousValue,
        switchedCountry: false,
        strippedPrefix: false,
      };
    }
    digits = capPhoneDigits(digits, currentCountry);
  }

  return {
    country: currentCountry,
    value: formatLocalPhoneDigits(digits, currentCountry),
    switchedCountry: false,
    strippedPrefix: false,
  };
}

/** Reformats an existing draft after the user picks another country. */
export function reformatPhoneForCountry(
  value: string,
  country: PhoneCountryCode
): string {
  const trimmed = value.trim();
  if (!trimmed || !PHONE_INPUT_CHARS.test(trimmed)) return value;
  if (trimmed.startsWith('+') || trimmed.startsWith('00')) return value;
  return formatLocalPhoneDigits(extractDigits(trimmed), country);
}

/**
 * Rewrites a national (or international `+` / `00`) phone input under
 * `country` as `+<digits>`, or `undefined` when it isn't phone text.
 */
function toInternationalInput(
  value: string,
  country: PhoneCountryCode
): string | undefined {
  const trimmed = value.trim();
  if (!trimmed || !PHONE_INPUT_CHARS.test(trimmed)) return undefined;
  if (trimmed.startsWith('+')) return trimmed;
  if (LEADING_DOUBLE_ZERO.test(trimmed)) return `+${trimmed.slice(2)}`;

  // The country picker already supplies the calling code, so prepend it
  // explicitly: bare national parsing strips a leading sequence matching the
  // country's own calling code (for example `4930…` under `+49`), while
  // `+<callingCode><digits>` preserves those digits and still drops national
  // trunk prefixes (such as `0` in UK/DE/FR or `1` in US).
  const localDigits = extractDigits(trimmed);
  if (!localDigits) return undefined;
  return `+${getCountryCallingCode(country)}${localDigits}`;
}

/**
 * Converts a national (or international `+` / `00`) phone input under
 * `country` into the canonical E.164 `+<digits>` string accepted by the
 * server, dropping national trunk prefixes (such as UK/DE/FR leading `0`).
 * Returns `undefined` when the input is not a possible phone number.
 */
export function toE164PhoneNumber(
  value: string,
  country: PhoneCountryCode
): string | undefined {
  const normalized = toInternationalInput(value, country);
  if (!normalized) return undefined;

  const parsed = parsePhoneNumberFromString(normalized, country);
  if (!parsed || parsed.ext || !parsed.isPossible()) return undefined;

  const digits = parsed.number.slice(1);
  if (
    !parsed.number.startsWith('+') ||
    digits.startsWith('0') ||
    digits.length < MIN_E164_DIGITS ||
    digits.length > MAX_E164_DIGITS
  ) {
    return undefined;
  }

  return parsed.number;
}

/** Whether `+<digits>` falls in a range its country assigns: the field's rule, which the server applies too. */
export function isValidE164PhoneNumber(e164: string): boolean {
  return parsePhoneNumberFromString(e164)?.isValid() ?? false;
}

export type PhoneNumberProblem = 'tooShort' | 'invalid';

/**
 * Why a phone input can't be saved under `country`: too few digits for any
 * of its numbers, or not a number it uses (`isValid` over the min metadata,
 * which checks each country's number ranges and lengths but not per-type
 * patterns). `undefined` when it can be saved.
 */
export function phoneNumberProblem(
  value: string,
  country: PhoneCountryCode
): PhoneNumberProblem | undefined {
  const international = toInternationalInput(value, country);
  if (!international) return 'invalid';
  if (validatePhoneNumberLength(international, country) === 'TOO_SHORT') {
    return 'tooShort';
  }

  const parsed = parsePhoneNumberFromString(international, country);
  if (!parsed?.isValid() || !toE164PhoneNumber(value, country)) {
    return 'invalid';
  }
  return undefined;
}

/** The country's example mobile number as the field formats it, or `''`. */
export function phoneExample(
  country: PhoneCountryCode,
  examples: Examples
): string {
  const example = getExampleNumber(country, examples);
  if (!example) return '';
  return formatLocalPhoneDigits(example.nationalNumber, country);
}

/**
 * Computes where the caret belongs in `formatted` after `raw` was reformatted,
 * preserving the number of significant phone characters before the caret.
 */
export function caretPositionAfterFormat(
  raw: string,
  rawCaret: number | null,
  formatted: string
): number {
  if (rawCaret === null || rawCaret >= raw.length) return formatted.length;

  let significantBefore = 0;
  for (let i = 0; i < Math.min(rawCaret, raw.length); i++) {
    const ch = raw[i];
    if ((ch >= '0' && ch <= '9') || ch === '+') significantBefore++;
  }

  if (significantBefore === 0) return 0;

  let seen = 0;
  for (let i = 0; i < formatted.length; i++) {
    const ch = formatted[i];
    if ((ch >= '0' && ch <= '9') || ch === '+') {
      seen++;
      if (seen === significantBefore) return i + 1;
    }
  }

  return formatted.length;
}
