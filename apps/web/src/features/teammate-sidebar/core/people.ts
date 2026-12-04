/**
 * The People pane's model: who an agent teammate knows and how it feels
 * about them.
 *
 * It follows the teammate's `people` capability
 * (`packages/teammate/behavior/capabilities/people`): one record per person,
 * dated acts that fade, and a feeling worked out from them on every read and
 * never stored. The relationship status, the feeling over time and the
 * per-interaction log are this pane's own; the capability has no source for
 * them yet.
 */

export const PEOPLE_DIMENSIONS = ['like', 'trust', 'respect'] as const;
export type PeopleDimension = (typeof PEOPLE_DIMENSIONS)[number];
export type Feeling = Readonly<Record<PeopleDimension, number>>;

export type Stance = 'warm' | 'neutral' | 'cold';

/** Where something was said: a chat message, a call, or mail. */
export type PeopleChannel = 'chat' | 'call' | 'mail';

export type Importance = 1 | 2 | 3;

type Act = Readonly<Record<PeopleDimension, number>> & {
  /** Days until its weight halves; 0 for an act that moves nothing. */
  readonly halfLife: number;
};

/**
 * The capability's act table (`rules.ts`), copied: what each act moves, and
 * how fast it fades. Change both together.
 */
const ACTS = {
  helped: { like: 10, trust: 6, respect: 6, halfLife: 60 },
  kept_word: { like: 1, trust: 10, respect: 3, halfLife: 90 },
  good_work: { like: 2, trust: 0, respect: 10, halfLife: 60 },
  straight_talk: { like: 0, trust: 6, respect: 5, halfLife: 60 },
  kind: { like: 10, trust: 2, respect: 0, halfLife: 30 },
  broke_word: { like: -3, trust: -18, respect: -6, halfLife: 180 },
  false_claim: { like: -4, trust: -20, respect: -8, halfLife: 180 },
  undermined: { like: -10, trust: -15, respect: -5, halfLife: 180 },
  pushed_past_no: { like: -4, trust: 0, respect: -4, halfLife: 30 },
  contempt: { like: -15, trust: 0, respect: -8, halfLife: 90 },
  flattery: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  told_how_to_feel: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  gossip: { like: 0, trust: 0, respect: 0, halfLife: 0 },
  bluster: { like: 0, trust: 0, respect: 0, halfLife: 0 },
} as const satisfies Record<string, Act>;

export type ActName = keyof typeof ACTS;

/** One dated thing a person did, as the agent saw it. */
export type Impression = {
  readonly at: string;
  readonly act: ActName;
  readonly importance: Importance;
};

const DAY_MS = 86_400_000;
/** Importance 3 counts more, and fades four times slower. */
const STRENGTH: Readonly<Record<Importance, number>> = { 1: 0.5, 2: 1, 3: 1.5 };
const LASTING: Readonly<Record<Importance, number>> = { 1: 1, 2: 1, 3: 4 };
/** The same act again inside this many days counts 1/2, 1/3, ... */
const STACK_DAYS = 30;

function daysBetween(from: string, to: Date): number {
  return (to.getTime() - Date.parse(from)) / DAY_MS;
}

/**
 * How the agent feels about someone at `now`, -100..100 per dimension, from
 * the impressions made by then. Later impressions don't count yet, so the
 * same function draws the feeling over time.
 */
export function feel(impressions: readonly Impression[], now: Date): Feeling {
  const sorted = impressions
    .filter((impression) => daysBetween(impression.at, now) >= 0)
    .toSorted((a, b) => Date.parse(a.at) - Date.parse(b.at));
  const seen = new Map<ActName, number[]>();
  const sums = { like: 0, trust: 0, respect: 0 };
  for (const impression of sorted) {
    const act = ACTS[impression.act];
    const at = Date.parse(impression.at);
    const before = (seen.get(impression.act) ?? []).filter(
      (earlier) => (at - earlier) / DAY_MS < STACK_DAYS
    );
    seen.set(impression.act, [...before, at]);
    if (act.halfLife === 0) continue;
    const halfLife = act.halfLife * LASTING[impression.importance];
    const left = 0.5 ** (daysBetween(impression.at, now) / halfLife);
    const weight =
      (STRENGTH[impression.importance] * left) / (before.length + 1);
    for (const dimension of PEOPLE_DIMENSIONS)
      sums[dimension] += act[dimension] * weight;
  }
  // A soft ceiling at ±100; `+ 0` so nothing is ever minus zero.
  const squash = (sum: number) => Math.round(100 * Math.tanh(sum / 60)) + 0;
  return {
    like: squash(sums.like),
    trust: squash(sums.trust),
    respect: squash(sums.respect),
  };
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

/** The feeling each day over the last `days`, oldest first, ending at `now`. */
export function feelingSeries(
  impressions: readonly Impression[],
  now: Date,
  days = 90
): FeelingPoint[] {
  const points: FeelingPoint[] = [];
  for (let back = days; back >= 0; back -= 1) {
    const at = new Date(now.getTime() - back * DAY_MS);
    points.push({ at: at.toISOString(), ...feel(impressions, at) });
  }
  return points;
}

/** Which way an act moved one dimension, and whether by a lot. */
export type Nudge = {
  readonly dimension: PeopleDimension;
  readonly up: boolean;
  readonly strong: boolean;
};

/** What an act moves, biggest first; empty for one that moves nothing. */
export function nudgesOf(act: ActName): Nudge[] {
  const values = ACTS[act];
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
