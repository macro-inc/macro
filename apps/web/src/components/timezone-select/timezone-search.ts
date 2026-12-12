import { formatLocale } from '@app/lib/i18n';
import type { TimezoneOption } from './types';

// CLDR's golden zone (the territory="001" mapping in supplemental/metaZones.xml)
// of each metazone it maps several zones to, west to east, under both names an
// engine may list it by.
const MAIN_ZONES = [
  'Pacific/Pago_Pago',
  'America/Juneau',
  'America/Los_Angeles',
  'America/Denver',
  'America/Mazatlan',
  'America/Whitehorse',
  'America/Chicago',
  'America/New_York',
  'America/Rio_Branco',
  'America/Halifax',
  'America/Manaus',
  'America/Buenos_Aires',
  'America/Argentina/Buenos_Aires',
  'America/Santiago',
  'America/Sao_Paulo',
  'America/Godthab',
  'America/Nuuk',
  'Atlantic/Canary',
  'Atlantic/Reykjavik',
  'Europe/London',
  'Africa/Lagos',
  'Europe/Paris',
  'Africa/Johannesburg',
  'Africa/Maputo',
  'Europe/Bucharest',
  'Africa/Nairobi',
  'Asia/Riyadh',
  'Europe/Moscow',
  'Asia/Dubai',
  'Europe/Samara',
  'Asia/Almaty',
  'Asia/Tashkent',
  'Asia/Calcutta',
  'Asia/Kolkata',
  'Asia/Bangkok',
  'Asia/Jakarta',
  'Asia/Krasnoyarsk',
  'Asia/Kuching',
  'Asia/Shanghai',
  'Australia/Perth',
  'Asia/Seoul',
  'Asia/Yakutsk',
  'Asia/Vladivostok',
  'Pacific/Saipan',
  'Australia/Adelaide',
  'Asia/Magadan',
  'Australia/Sydney',
  'Asia/Kamchatka',
  'Pacific/Majuro',
  'Pacific/Auckland',
];

// English locales whose abbreviations the main zones also answer to: EST from
// the US, IST from India, BST and CET from Britain, AEST from Australia.
const ABBREVIATION_LOCALES = [
  'en-US',
  'en-GB',
  'en-IN',
  'en-AU',
  'en-CA',
  'en-NZ',
  'en-ZA',
];

const ZONES_PER_SLICE = 20;
const MAIN_ZONES_PER_SLICE = 4;

interface ZoneNames {
  city: string;
  longNames: string[];
  commonNames: string[];
  names: string[];
  abbreviations: Set<string>;
  mainRank: number;
}

interface SearchTables {
  zones: Map<string, ZoneNames | null>;
  longNameAbbreviations: Map<string, Set<string>>;
}

interface SearchIndex extends SearchTables {
  steps: Generator<void, void>;
  done: boolean;
}

const indexes = new Map<string, SearchIndex>();

/**
 * Lowercase, accents dropped, `_` and a hyphen after a letter as a space, and
 * a typographic minus as `-`: São Paulo is sao paulo, GMT−5 is gmt-5.
 */
export function foldTimeZoneText(text: string): string {
  return text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replaceAll('_', ' ')
    .replaceAll('−', '-')
    .replace(/[‘’]/g, "'")
    .replace(/(\p{L})-(?=\p{L}|$)/gu, '$1 ');
}

function seasonDates(): Date[] {
  const year = new Date().getFullYear();
  return [new Date(year, 0, 15), new Date(year, 6, 15)];
}

function formatter(
  zone: string,
  locale: string,
  style: 'short' | 'long' | 'shortGeneric' | 'longGeneric'
) {
  return new Intl.DateTimeFormat(locale, {
    timeZone: zone,
    timeZoneName: style,
  });
}

function timeZoneName(format: Intl.DateTimeFormat, date: Date): string {
  return (
    format.formatToParts(date).find((part) => part.type === 'timeZoneName')
      ?.value ?? ''
  );
}

function abbreviation(name: string): string | undefined {
  return /^\p{L}+$/u.test(name) ? foldTimeZoneText(name) : undefined;
}

function zoneNames(
  zone: string,
  locale: string,
  dates: Date[]
): ZoneNames | null {
  try {
    const short = formatter(zone, locale, 'short');
    const long = formatter(zone, locale, 'long');
    const longNames = dates.map((date) =>
      foldTimeZoneText(timeZoneName(long, date))
    );
    const generic = foldTimeZoneText(
      timeZoneName(formatter(zone, locale, 'longGeneric'), dates[0])
    );
    const commonNames = [...new Set([generic, ...longNames])];
    return {
      city: foldTimeZoneText(zone.split('/').at(-1) ?? zone),
      longNames,
      commonNames,
      names: [foldTimeZoneText(zone), ...commonNames],
      abbreviations: new Set(
        dates.flatMap((date) => abbreviation(timeZoneName(short, date)) ?? [])
      ),
      mainRank: MAIN_ZONES.indexOf(zone),
    };
  } catch {
    return null;
  }
}

// A main zone's English abbreviations go to every zone with the same long name
// on that date, so Brisbane answers to Sydney's AEST and Phoenix to MST.
function* indexSteps(
  index: SearchTables,
  locale: string
): Generator<void, void> {
  const dates = seasonDates();
  const zones = ['UTC', ...Intl.supportedValuesOf('timeZone')];
  for (const [position, zone] of zones.entries()) {
    index.zones.set(zone, zoneNames(zone, locale, dates));
    if (position % ZONES_PER_SLICE === ZONES_PER_SLICE - 1) yield;
  }
  let mains = 0;
  for (const [zone, names] of index.zones) {
    if (!names || names.mainRank < 0) continue;
    const english = ABBREVIATION_LOCALES.map((name) =>
      formatter(zone, name, 'short')
    );
    const generic = abbreviation(
      timeZoneName(formatter(zone, 'en-US', 'shortGeneric'), dates[0])
    );
    for (const [at, date] of dates.entries()) {
      const longName = names.longNames[at] ?? '';
      const extra = index.longNameAbbreviations.get(longName) ?? new Set();
      for (const format of english) {
        const name = abbreviation(timeZoneName(format, date));
        if (name) extra.add(name);
      }
      if (generic) extra.add(generic);
      index.longNameAbbreviations.set(longName, extra);
    }
    if (++mains % MAIN_ZONES_PER_SLICE === 0) yield;
  }
}

function searchIndex(locale: string): SearchIndex {
  const existing = indexes.get(locale);
  if (existing) return existing;
  const tables: SearchTables = {
    zones: new Map(),
    longNameAbbreviations: new Map(),
  };
  const index = { ...tables, steps: indexSteps(tables, locale), done: false };
  indexes.set(locale, index);
  return index;
}

function readyIndex(locale: string): SearchIndex {
  const index = searchIndex(locale);
  while (!index.done) index.done = !!index.steps.next().done;
  return index;
}

/**
 * Builds the search names in short tasks, so a search soon after a picker
 * appears doesn't wait on hundreds of Intl formatters.
 */
export function prepareTimeZoneSearch(locale = formatLocale()) {
  const index = searchIndex(locale);
  const step = () => {
    if (index.done) return;
    index.done = !!index.steps.next().done;
    if (!index.done) setTimeout(step);
  };
  setTimeout(step);
}

function wordStartsWith(text: string, query: string): boolean {
  for (
    let at = text.indexOf(query);
    at !== -1;
    at = text.indexOf(query, at + 1)
  ) {
    if (at === 0 || !/[\p{L}\p{N}]/u.test(text[at - 1] ?? '')) return true;
  }
  return false;
}

function namesFor(
  index: SearchTables,
  option: TimezoneOption,
  locale: string
): ZoneNames {
  let names = index.zones.get(option.value);
  if (names === undefined) {
    names = zoneNames(option.value, locale, seasonDates());
    index.zones.set(option.value, names);
  }
  return (
    names ?? {
      city: foldTimeZoneText(option.value.split('/').at(-1) ?? option.value),
      longNames: [],
      commonNames: [],
      names: [foldTimeZoneText(option.label)],
      abbreviations: new Set(),
      mainRank: -1,
    }
  );
}

function matchTier(
  index: SearchTables,
  zone: ZoneNames,
  shownName: string | undefined,
  query: string
): number | undefined {
  if (
    zone.abbreviations.has(query) ||
    shownName === query ||
    zone.longNames.some((name) =>
      index.longNameAbbreviations.get(name)?.has(query)
    )
  )
    return 0;
  if (
    zone.city.startsWith(query) ||
    zone.commonNames.some((name) => wordStartsWith(name, query))
  )
    return 1;
  const names = [...zone.names, ...zone.abbreviations];
  if (shownName) names.push(shownName);
  const startsAWord = (part: string) =>
    names.some((name) => wordStartsWith(name, part));
  const words = query.split(' ');
  if (startsAWord(query) || (words.length > 1 && words.every(startsAWord)))
    return 2;
  if (names.some((name) => name.includes(query))) return 3;
  return undefined;
}

/**
 * The zones matching `query`, best first: an exact abbreviation (EST, IST) or
 * the offset a row shows (GMT+9), then a city starting with it or a common name
 * with a word that does (Tokyo, Eastern), any word starting with it or with
 * each of its words (Japan time), and anywhere. Within each, the
 * current zone, the device's zone, then main zones: for an abbreviation
 * several names share, the one whose name most of its zones carry (GMT gives
 * Reykjavik before the Canaries), else west to east. Then list order.
 */
export function searchTimeZones<Option extends TimezoneOption>(
  options: readonly Option[],
  query: string,
  {
    current,
    device = Intl.DateTimeFormat().resolvedOptions().timeZone,
    locale = formatLocale(),
  }: { current?: string; device?: string; locale?: string } = {}
): Option[] {
  const folded = foldTimeZoneText(query).trim().replace(/\s+/g, ' ');
  if (!folded) return [...options];
  const index = readyIndex(locale);
  const hits = options.flatMap((option, position) => {
    const zone = namesFor(index, option, locale);
    const shownName = option.shortName && foldTimeZoneText(option.shortName);
    const tier = matchTier(index, zone, shownName, folded);
    return tier === undefined ? [] : [{ option, zone, tier, position }];
  });
  type Hit = (typeof hits)[number];
  const abbreviationGroups = new Map<string, number>();
  for (const { tier, zone } of hits) {
    if (tier !== 0) continue;
    const name = zone.longNames[0] ?? '';
    abbreviationGroups.set(name, (abbreviationGroups.get(name) ?? 0) + 1);
  }
  const priority = ({ option, zone }: Hit) => {
    if (option.value === current) return 0;
    if (option.value === device) return 1;
    return zone.mainRank >= 0 ? 2 : 3;
  };
  const groupSize = ({ tier, zone }: Hit) =>
    tier === 0 ? (abbreviationGroups.get(zone.longNames[0] ?? '') ?? 0) : 0;
  return hits
    .sort(
      (a, b) =>
        a.tier - b.tier ||
        priority(a) - priority(b) ||
        (priority(a) === 2
          ? groupSize(b) - groupSize(a) || a.zone.mainRank - b.zone.mainRank
          : 0) ||
        a.position - b.position
    )
    .map((hit) => hit.option);
}
