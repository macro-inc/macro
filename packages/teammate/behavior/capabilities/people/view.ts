/**
 * The owner's view of who the agent knows: what the People pane shows, read
 * on the computer by `people-view.ts` and answered to Macro for the agent's
 * owner alone. Feelings are worked out here as everywhere, from the events,
 * by the rules. Pure. What it shows and leaves out: DESIGN.md, "The owner's
 * view".
 */
import { createHash } from 'node:crypto';
import { current } from './card.ts';
import {
  actOf,
  byTime,
  type Channel,
  type Event,
  type Feeling,
  feel,
  type Importance,
  isInert,
  maxEvents,
  type Stance,
  stance,
} from './rules.ts';
import type { Person } from './store.ts';

/** Rows in a list at most: the most recently seen first. */
export const maxRows = 500;
/** Interactions on a card at most: the newest. */
export const maxInteractions = maxEvents;
/** Days the feeling is drawn over: one point a day, today's included. */
export const seriesDays = 90;

// A record is the agent's own file: text from it is cut to size, so no
// record can make an answer too large.
const maxName = 200;
const maxSummary = 500;
const maxReflection = 600;

const keyLength = 16;
const dayMs = 24 * 60 * 60 * 1000;

const hash = (text: string): string =>
  createHash('sha256').update(text).digest('hex').slice(0, keyLength);

/** The opaque key a person goes by outside the computer: the first 16 hex of their id's sha256. */
export const personKey = (id: string): string => hash(id);

export type PersonRow = {
  readonly key: string;
  /** Their Macro id, `macro|…`. */
  readonly userId: string;
  readonly name: string;
  readonly feeling: Feeling;
  readonly stance: Stance;
  /** Something they did still counts: a remembered event that moves a feeling. */
  readonly known: boolean;
  readonly lastContact: string | null;
  readonly forgotten: boolean;
};

export type Interaction = {
  /** Opaque: never the message's id. */
  readonly id: string;
  readonly at: string;
  readonly channel: Channel | null;
  /** The agent's note; empty when forgotten or said in private. */
  readonly summary: string;
  readonly act: string;
  readonly importance: Importance;
  readonly private: boolean;
  /** What the act moves, from the rules' table. */
  readonly moved: Feeling;
};

export type SeriesPoint = Feeling & { readonly at: string };

export type PersonView = PersonRow & {
  readonly firstMet: string | null;
  readonly interactionCount: number | null;
  /** Not counted by channel yet. */
  readonly byChannel: null;
  readonly forgottenAt: string | null;
  readonly reflection: { readonly at: string; readonly text: string } | null;
  /** Newest first. */
  readonly interactions: readonly Interaction[];
  /** One point a day, oldest first, ending now. */
  readonly series: readonly SeriesPoint[];
};

const cut = (text: string, length: number): string => text.slice(0, length);

/**
 * An instant as the answer carries it: RFC 3339 in UTC, whatever form of it
 * the record holds (`At` takes anything Temporal reads, a bracketed zone or
 * a missing seconds field among them), so no record's spelling can make
 * Macro refuse the whole answer.
 */
const instant = (text: string): string =>
  Temporal.Instant.from(text).toString();

/** The most a count can be: Macro reads it as an unsigned 32-bit number. */
const maxCount = 2 ** 32 - 1;

/** A count Macro can read, or none: a record may hold any number, and one past `maxCount` shows as `maxCount`. */
const count = (value: number | undefined): number | null =>
  value !== undefined && Number.isSafeInteger(value) && value >= 0
    ? Math.min(value, maxCount)
    : null;

const newest = (events: readonly Event[]): Event | undefined =>
  [...events].sort(byTime).at(-1);

/**
 * Forgotten, and nothing notable since: an event newer than the forgetting
 * means they're known again. A record from before `forgottenAt` was kept
 * says so by its newest event.
 */
const isForgotten = (person: Person): boolean => {
  const last = newest(person.events);
  const { forgottenAt } = person;
  if (forgottenAt === undefined) return last?.forgotten === true;
  return last === undefined || byTime(last, { at: forgottenAt }) <= 0;
};

const lastContact = (person: Person): string | null => {
  const last = person.seen?.last ?? newest(person.events)?.at;
  return last === undefined ? null : instant(last);
};

export const row = (person: Person, now: Temporal.Instant): PersonRow => {
  const feeling = feel(person.events, now);
  return {
    key: personKey(person.id),
    userId: person.id,
    name: cut(person.name, maxName),
    feeling,
    stance: stance(feeling),
    known: person.events.some(
      ({ act, forgotten }) => forgotten !== true && !isInert(act)
    ),
    lastContact: lastContact(person),
    forgotten: isForgotten(person),
  };
};

/** The rows for a list: the most recently seen first, at most `maxRows`. */
export const rows = (
  people: readonly Person[],
  now: Temporal.Instant
): readonly PersonRow[] =>
  people
    .map((person) => row(person, now))
    .sort(
      (a, b) =>
        (b.lastContact === null ? 0 : Date.parse(b.lastContact)) -
          (a.lastContact === null ? 0 : Date.parse(a.lastContact)) ||
        a.name.localeCompare(b.name) ||
        a.key.localeCompare(b.key)
    )
    .slice(0, maxRows);

/**
 * `index` is the event's place in the record. A forgotten event has lost its
 * source, so its place keeps its id apart from another of the same act and
 * instant; every other event's id holds across reads.
 */
const interaction = (event: Event, index: number): Interaction => {
  const { like, trust, respect } = actOf(event.act);
  // A private note is theirs and the agent's alone, and a forgotten one is gone.
  const hidden = event.private || event.forgotten === true;
  const source = event.source === '' ? `#${index}` : event.source;
  return {
    id: hash(`${source}\n${event.act}\n${event.at}`),
    at: instant(event.at),
    channel: event.channel ?? null,
    summary: hidden ? '' : cut(event.note, maxSummary),
    act: event.act,
    importance: event.importance,
    private: event.private,
    moved: { like, trust, respect },
  };
};

/** The feeling each day over the last `seriesDays`, from the events made by then. */
const series = (
  events: readonly Event[],
  now: Temporal.Instant
): readonly SeriesPoint[] => {
  const dated = events.map((event) => ({
    event,
    ms: Temporal.Instant.from(event.at).epochMilliseconds,
  }));
  return Array.from({ length: seriesDays + 1 }, (_, index) => {
    const ms = now.epochMilliseconds - (seriesDays - index) * dayMs;
    const at = Temporal.Instant.fromEpochMilliseconds(ms);
    const then = dated.flatMap(({ event, ms: made }) =>
      made <= ms ? [event] : []
    );
    return { at: at.toString(), ...feel(then, at) };
  });
};

export const view = (person: Person, now: Temporal.Instant): PersonView => {
  const base = row(person, now);
  // The shared reflection only: the private one is written from what they said to the agent alone.
  const reflection = current(person, base.feeling);
  return {
    ...base,
    firstMet: person.seen === undefined ? null : instant(person.seen.first),
    interactionCount: count(person.seen?.count),
    byChannel: null,
    forgottenAt:
      person.forgottenAt === undefined ? null : instant(person.forgottenAt),
    reflection:
      reflection === undefined || reflection.shared === ''
        ? null
        : {
            at: instant(reflection.at),
            text: cut(reflection.shared, maxReflection),
          },
    interactions: person.events
      .map((event, index) => ({ event, index }))
      .sort((a, b) => byTime(a.event, b.event))
      .reverse()
      .slice(0, maxInteractions)
      .map(({ event, index }) => interaction(event, index)),
    series: series(person.events, now),
  };
};
