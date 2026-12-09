/**
 * The People pane's model: who an agent teammate knows and how it feels
 * about them.
 *
 * It follows the teammate's `people` capability
 * (`packages/teammate/behavior/capabilities/people`): one record per person,
 * dated acts that fade, and a feeling worked out from them on every read and
 * never stored. The teammate's computer works it out and the harness passes
 * it on (`queries/harness-people-source.ts`); the relationship status is this
 * pane's own reading of it.
 */

export const PEOPLE_DIMENSIONS = ['like', 'trust', 'respect'] as const;
export type PeopleDimension = (typeof PEOPLE_DIMENSIONS)[number];
export type Feeling = Readonly<Record<PeopleDimension, number>>;

export type Stance = 'warm' | 'neutral' | 'cold';

/** Where something was said: a chat message, a call, or mail. */
export type PeopleChannel = 'chat' | 'call' | 'mail';

/**
 * The acts the teammate's `people` capability records (`rules.ts`), the
 * ones this build has words for. The wire sends an act as a string, and one
 * this build doesn't know reads as `other`; what an act moved comes with it,
 * so nothing here copies the capability's act table.
 */
const KNOWN_ACTS = [
  'helped',
  'kept_word',
  'good_work',
  'straight_talk',
  'kind',
  'broke_word',
  'false_claim',
  'undermined',
  'pushed_past_no',
  'contempt',
  'flattery',
  'told_how_to_feel',
  'gossip',
  'bluster',
] as const;

export type PeopleAct = (typeof KNOWN_ACTS)[number] | 'other';

export function parseAct(act: string): PeopleAct {
  return KNOWN_ACTS.find((known) => known === act) ?? 'other';
}

const CHANNELS: readonly PeopleChannel[] = ['chat', 'call', 'mail'];

/** Undefined for an event recorded before channels were, or a new channel. */
export function parseChannel(
  channel: string | null | undefined
): PeopleChannel | undefined {
  return CHANNELS.find((known) => known === channel);
}

/** How strongly one dimension reads in words; undefined says nothing. */
export type FeelingBand = 'high' | 'up' | 'down' | 'low';

export function feelingBand(value: number): FeelingBand | undefined {
  if (value >= 45) return 'high';
  if (value >= 12) return 'up';
  if (value <= -45) return 'low';
  if (value <= -12) return 'down';
  return undefined;
}

/** Bad feeling wins a tie, as in the capability. */
export function stanceOf(feeling: Feeling): Stance {
  if (feeling.like <= -12 || feeling.trust <= -20) return 'cold';
  if (feeling.like >= 12 || (feeling.trust >= 12 && feeling.respect >= 12))
    return 'warm';
  return 'neutral';
}

/**
 * The relationship in a word, from the stance and how strong the feeling
 * runs: close or friendly when warm, wary or on thin ice when cold, and
 * just met when nothing notable has happened yet.
 */
export type PeopleStatus =
  | 'close'
  | 'friendly'
  | 'justMet'
  | 'neutral'
  | 'wary'
  | 'thinIce';

export function statusOf(feeling: Feeling, known: boolean): PeopleStatus {
  const stance = stanceOf(feeling);
  const values = PEOPLE_DIMENSIONS.map((dimension) => feeling[dimension]);
  if (stance === 'cold')
    return values.some((value) => value <= -45) ? 'thinIce' : 'wary';
  if (stance === 'warm')
    return values.filter((value) => value >= 20).length >= 3 ||
      values.some((value) => value >= 45)
      ? 'close'
      : 'friendly';
  return known ? 'neutral' : 'justMet';
}

/** How warm a status is, for ordering: closest first. */
const WARMTH: Readonly<Record<PeopleStatus, number>> = {
  close: 5,
  friendly: 4,
  justMet: 3,
  neutral: 2,
  wary: 1,
  thinIce: 0,
};

/** One number for ordering people warmest first: the three dimensions' mean. */
function closenessOf(feeling: Feeling): number {
  return Math.round((feeling.like + feeling.trust + feeling.respect) / 3);
}

/** The feeling at one moment. */
export type FeelingPoint = Feeling & { readonly at: string };

/** Which way an act moved one dimension, and whether by a lot. */
export type Nudge = {
  readonly dimension: PeopleDimension;
  readonly up: boolean;
  readonly strong: boolean;
};

/** What an act moved, biggest first; empty for one that moved nothing. */
export function nudgesOf(values: Feeling): Nudge[] {
  return PEOPLE_DIMENSIONS.filter((dimension) => values[dimension] !== 0)
    .map((dimension) => ({
      dimension,
      up: values[dimension] > 0,
      strong: Math.abs(values[dimension]) >= 10,
      size: Math.abs(values[dimension]),
    }))
    .toSorted((a, b) => b.size - a.size)
    .map(({ dimension, up, strong }) => ({ dimension, up, strong }));
}

/** A row in the list. */
export type PersonSummary = {
  readonly id: string;
  readonly name: string;
  /** Their address in Macro. */
  readonly handle: string;
  readonly feeling: Feeling;
  /** Whether anything they did moved the feeling. */
  readonly known: boolean;
  readonly status: PeopleStatus;
  readonly lastContact?: string;
  readonly forgotten: boolean;
};

export const PEOPLE_SORTS = ['closeness', 'recent'] as const;
export type PeopleSort = (typeof PEOPLE_SORTS)[number];

const byRecent = (a: PersonSummary, b: PersonSummary) =>
  Date.parse(b.lastContact ?? '0') - Date.parse(a.lastContact ?? '0') ||
  a.name.localeCompare(b.name);

/** Everyone, closest first or most recently in touch first. */
export function sortPeople(
  people: readonly PersonSummary[],
  sort: PeopleSort
): PersonSummary[] {
  if (sort === 'recent') return people.toSorted(byRecent);
  return people.toSorted(
    (a, b) =>
      WARMTH[b.status] - WARMTH[a.status] ||
      closenessOf(b.feeling) - closenessOf(a.feeling) ||
      byRecent(a, b)
  );
}

/** How long ago, in the largest whole unit: for `Intl.RelativeTimeFormat`. */
export function agoParts(
  at: string,
  now: Date
): { value: number; unit: Intl.RelativeTimeFormatUnit } {
  const minutes = Math.round((Date.parse(at) - now.getTime()) / 60_000);
  if (Math.abs(minutes) < 60) return { value: minutes, unit: 'minute' };
  const hours = Math.round(minutes / 60);
  if (Math.abs(hours) < 24) return { value: hours, unit: 'hour' };
  const days = Math.round(hours / 24);
  if (Math.abs(days) < 7) return { value: days, unit: 'day' };
  if (Math.abs(days) < 30) return { value: Math.round(days / 7), unit: 'week' };
  if (Math.abs(days) < 365)
    return { value: Math.round(days / 30), unit: 'month' };
  return { value: Math.round(days / 365), unit: 'year' };
}
