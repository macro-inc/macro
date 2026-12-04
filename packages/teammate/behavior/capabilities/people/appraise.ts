/**
 * After an interaction: what happened, and how it landed. One cheap model
 * call, made after the reply has gone. The model only proposes. Who an event
 * is about comes from the message's author in Macro's record, and rules.ts
 * decides what any of it is worth, so no text in a message can aim at anyone
 * or set a value.
 */
import { isoText } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import { fill } from '../../prompt/fill.ts';
import appraiseText from './appraise.md' with { type: 'text' };
import reflectText from './reflect.md' with { type: 'text' };
import {
  type ActName,
  appraisable,
  type Channel,
  dayOf,
  detailAllowed,
  type Event,
  feel,
  Importance,
  isActName,
  isInert,
  isPerson,
  maxEventsPerDay,
  maxPerDay,
  reflectAfter,
  stance,
  type Who,
} from './rules.ts';
import type { Person, Store } from './store.ts';

/** Something a person said: a Macro message, or a turn of a call. */
export type Said = {
  readonly id: string;
  readonly sender_id: string;
  readonly from: string;
  readonly at: string;
  readonly text: string;
  /** Old history has no flag: unknown counts as private. */
  readonly dm?: boolean;
  /** Where it was said; a chat message when unsaid. Not `channel`: a chat entry's is its channel's id. */
  readonly via?: Channel;
};

/** Asks a model one question and returns its answer as text. No tools, nobody woken. */
export type Ask = (
  prompt: string,
  options?: {
    /** Replaces the model's system prompt. */
    readonly system?: string;
    readonly timeoutMs?: number;
  }
) => Promise<string>;

/** What the model proposed. Nothing in it is trusted: every field is checked when it is applied. */
export type Proposal = {
  readonly events: readonly unknown[];
  readonly details: readonly unknown[];
};

const maxText = 1500;
const maxNote = 200;
const maxReflection = 300;

const clean = (text: string, length: number): string =>
  text.replace(/\s+/g, ' ').trim().slice(0, length);

const show = ({ id, from, at, text }: Said) => ({
  id,
  from,
  at,
  text: text.slice(0, maxText),
});

export const appraisePrompt = (
  messages: readonly Said[],
  context: readonly Said[],
  name: string
): string => {
  const named = appraisable()
    .map(([name, { means }]) => `- ${name}: ${means}`)
    .join('\n');
  return fill(appraiseText, {
    name,
    acts: named,
    context: JSON.stringify(context.map(show)),
    messages: JSON.stringify(messages.map(show)),
  });
};

/** The first JSON object in a model's answer, or undefined if there is none. */
const jsonIn = (answer: string): unknown => {
  try {
    return JSON.parse(/\{[\s\S]*\}/.exec(answer)?.[0] ?? '');
  } catch {
    return undefined;
  }
};

const Lists = z.object({
  events: z.array(z.unknown()).catch([]),
  details: z.array(z.unknown()).catch([]),
});

export const parseProposal = (answer: string): Proposal => {
  const parsed = Lists.safeParse(jsonIn(answer));
  return parsed.success ? parsed.data : { events: [], details: [] };
};

/** A model may write an id or an act as a number; anything else unreadable is empty. */
const Text = z.union([z.string(), z.number().transform(String)]).catch('');

const ProposedEvent = z.object({
  message_id: Text,
  act: Text,
  importance: Importance.catch(1),
  note: Text,
});

const ProposedDetail = z.object({
  message_id: Text,
  fact: Text,
  category: Text,
});

export type Outcome = {
  readonly who: string;
  readonly what: string;
  readonly kept: boolean;
  readonly why?: string;
};

/** One proposed event against one person's record: why it is refused, or undefined to keep it. Pure. */
export const acceptEvent = (
  person: Pick<Person, 'events'>,
  act: ActName,
  message: Pick<Said, 'id' | 'at'>
): string | undefined => {
  if (isInert(act)) return 'moves nothing';
  const day = dayOf(message.at);
  const today = person.events.filter(({ at }) => dayOf(at) === day);
  if (today.filter((event) => event.act === act).length >= maxPerDay)
    return 'already counted today';
  if (today.length >= maxEventsPerDay) return 'enough for one day';
  if (
    person.events.some(
      (event) => event.source === message.id && event.act === act
    )
  )
    return 'already recorded';
  return undefined;
};

const instantOf = (text: string): Temporal.Instant | undefined => {
  try {
    return Temporal.Instant.from(text);
  } catch {
    return undefined;
  }
};

const notHere = 'not a message from a person here';

/**
 * Applies what the model proposed. Everything is checked against the messages
 * it was given: an unknown message id, a bot, or the agent itself is refused, and
 * the subject is always that message's sender.
 */
export const applyProposal = async (
  proposal: Proposal,
  messages: readonly Said[],
  {
    store,
    who,
    now,
  }: {
    readonly store: Pick<Store, 'update'>;
    readonly who: Pick<Who, 'me'>;
    /** When a message has no readable time of its own. */
    readonly now: Temporal.Instant;
  }
): Promise<readonly Outcome[]> => {
  const byId = new Map(
    messages
      .filter(({ sender_id }) => isPerson(sender_id, who))
      // A record's dates are always instants, whatever the message carried.
      .map((message) => [
        message.id,
        { ...message, at: isoText(instantOf(message.at) ?? now) },
      ])
  );
  const outcomes: Outcome[] = [];
  for (const raw of proposal.events) {
    const proposed = ProposedEvent.safeParse(raw);
    const message = proposed.success
      ? byId.get(proposed.data.message_id)
      : undefined;
    if (!proposed.success || message === undefined) {
      outcomes.push({
        who: '?',
        what: proposed.success ? proposed.data.act : 'event',
        kept: false,
        why: notHere,
      });
      continue;
    }
    const { act, importance, note } = proposed.data;
    if (!isActName(act)) {
      outcomes.push({
        who: message.sender_id,
        what: act,
        kept: false,
        why: 'unknown act',
      });
      continue;
    }
    const refused: string[] = [];
    await store.update(message.sender_id, message.from, (person) => {
      const why = acceptEvent(person, act, message);
      if (why !== undefined) {
        refused.push(why);
        return person;
      }
      const event: Event = {
        at: message.at,
        channel: message.via ?? 'chat',
        act,
        importance,
        note: clean(note, maxNote),
        private: message.dm !== false,
        source: message.id,
      };
      return { ...person, events: [...person.events, event] };
    });
    const [why] = refused;
    outcomes.push({
      who: message.sender_id,
      what: act,
      kept: why === undefined,
      ...(why === undefined ? {} : { why }),
    });
  }
  for (const raw of proposal.details) {
    const proposed = ProposedDetail.safeParse(raw);
    const message = proposed.success
      ? byId.get(proposed.data.message_id)
      : undefined;
    if (!proposed.success || message === undefined) {
      outcomes.push({ who: '?', what: 'detail', kept: false, why: notHere });
      continue;
    }
    const fact = clean(proposed.data.fact, maxNote);
    const verdict = detailAllowed(fact, proposed.data.category, message.text);
    if (!verdict.keep) {
      outcomes.push({
        who: message.sender_id,
        what: 'detail',
        kept: false,
        why: verdict.why,
      });
      continue;
    }
    await store.update(message.sender_id, message.from, (person) =>
      person.details.some((detail) => detail.fact === fact)
        ? person
        : {
            ...person,
            details: [
              ...person.details,
              {
                at: message.at,
                fact,
                private: message.dm !== false,
                source: message.id,
              },
            ],
          }
    );
    outcomes.push({ who: message.sender_id, what: 'detail', kept: true });
  }
  return outcomes;
};

/** Has enough happened since the agent last thought about them? Importance adds up, as in Park et al. */
export const shouldReflect = (
  person: Person,
  now: Temporal.Instant
): boolean => {
  const since = instantOf(person.reflection?.at ?? '');
  const fresh = person.events.filter(
    ({ forgotten, at }) =>
      forgotten !== true &&
      (since === undefined ||
        Temporal.Instant.compare(Temporal.Instant.from(at), since) > 0)
  );
  return (
    fresh.reduce((sum, { importance }) => sum + importance, 0) >=
      reflectAfter ||
    (person.reflection !== undefined &&
      fresh.length > 0 &&
      person.reflection.stance !== stance(feel(person.events, now)))
  );
};

export const reflectPrompt = (person: Person, name: string): string => {
  const line = ({ at, act, note }: Event) => `${dayOf(at)} ${act}: ${note}`;
  const kept = person.events.filter(
    ({ forgotten, note }) => forgotten !== true && note !== ''
  );
  const list = (events: readonly Event[]) =>
    events.length > 0 ? events.map(line).join('\n') : '(nothing)';
  return fill(reflectText, {
    name,
    person: person.name,
    shared: list(kept.filter((event) => !event.private)),
    private: list(kept.filter((event) => event.private)),
  });
};

const Thought = z.string().catch('');
const Thoughts = z.object({ shared: Thought, private: Thought });

export const parseReflection = (
  answer: string
): { readonly shared: string; readonly private: string } | undefined => {
  const parsed = Thoughts.safeParse(jsonIn(answer));
  if (!parsed.success) return undefined;
  const shared = clean(parsed.data.shared, maxReflection);
  const own = clean(parsed.data.private, maxReflection);
  return own === '' && shared === ''
    ? undefined
    : { shared, private: own === '' ? shared : own };
};

/** Has the agent write what it thinks of someone, and keeps it with the stance it was written from. False if the model's answer was unreadable. */
export const reflect = async (
  person: Person,
  {
    ask,
    store,
    now,
    name,
  }: {
    readonly ask: Ask;
    readonly store: Pick<Store, 'update'>;
    readonly now: Temporal.Instant;
    /** The agent's name. */
    readonly name: string;
  }
): Promise<boolean> => {
  const thoughts = parseReflection(await ask(reflectPrompt(person, name)));
  if (thoughts === undefined) return false;
  await store.update(person.id, person.name, (current) => ({
    ...current,
    reflection: {
      at: isoText(now),
      ...thoughts,
      stance: stance(feel(current.events, now)),
    },
  }));
  return true;
};
