/**
 * The people area's working parts, made from its ports: showing a run the
 * people in front of it, and recording what an exchange showed about them.
 * Everything that touches a record, a model or the log goes through here.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Log } from '../../context/log.ts';
import type { People } from '../../contracts.ts';
import {
  type Ask,
  applyProposal,
  appraisePrompt,
  detailOutcome,
  nameOf,
  type Outcome,
  parseProposal,
  reflect,
  type Said,
} from './appraise.ts';
import { type Present, section, shown } from './card.ts';
import type { AuthorOf } from './macro.ts';
import { byTime, isPerson, type Who } from './rules.ts';
import { type Person, type Store, touched } from './store.ts';
import { worthAppraising } from './transcript.ts';

export type Keeping = {
  readonly store: Store;
  readonly who: Who;
  readonly ask: Ask;
  readonly authorOf: AuthorOf;
  /** The "people here" section for a prompt, and a log line saying who the run was shown. Empty when nobody's a person. */
  readonly section: (
    people: readonly Present[],
    run: string
  ) => Promise<string>;
  /** Appraises what people said, records what holds up, and reflects on anyone it moved. */
  readonly appraise: (
    messages: readonly Said[],
    context: readonly Said[]
  ) => Promise<readonly Outcome[]>;
  /**
   * Every interaction comes through here: a chat reply, a call (a group
   * included), mail. Each person in it gets an entry (made on their first)
   * and the interaction counted, with no model; then, unless its senders are
   * unproven or it's too slight to read, it is appraised.
   */
  readonly observe: (interaction: Interaction) => Promise<readonly Outcome[]>;
};

/** Something that happened between the agent and people: what they said, and what else to read it against. */
export type Interaction = {
  /** The channel, call or mail thread it happened in. */
  readonly where: string;
  readonly messages: readonly Said[];
  /** What else was said around it, the agent's own lines included. A chat's recent history when left out. */
  readonly context?: readonly Said[];
  /** Others who were there and said nothing that is read (a group call's): seen and counted all the same. */
  readonly present?: readonly string[];
  /**
   * Who sent it isn't proven (mail's From is the sender's claim): its people
   * are seen and counted, and nothing they said is appraised, so nobody can
   * put words on someone else's record.
   */
  readonly unproven?: boolean;
};

export const keeping = ({
  store,
  who,
  ask,
  authorOf,
  recent,
  log,
  stream,
  clock,
}: {
  readonly store: Store;
  readonly who: Who;
  readonly ask: Ask;
  readonly authorOf: AuthorOf;
  /** The last lines of a conversation, oldest first: the appraiser's context. */
  readonly recent: (channelId: string) => Promise<readonly Said[]>;
  readonly log: Pick<Log, 'event'>;
  readonly stream: string;
  readonly clock: Pick<Clock, 'now'>;
}): Keeping => {
  /** A message's time as an instant; one it can't read counts as now. */
  const atOf = (message: Said): { readonly at: string } => {
    try {
      return { at: Temporal.Instant.from(message.at).toString() };
    } catch {
      return { at: clock.now().toString() };
    }
  };
  const appraise: Keeping['appraise'] = async (messages, context) => {
    const outcomes = await applyProposal(
      parseProposal(await ask(appraisePrompt(messages, context, who.name))),
      messages,
      { store, who, now: clock.now() }
    );
    for (const outcome of outcomes) await log.event(stream, outcome);
    // Anyone this moved gets thought about again, so a reflection is never older than what it's about.
    // A detail moves no feeling: only a kept event does.
    const moved = new Set(
      outcomes
        .filter(({ kept, what }) => kept && what !== detailOutcome)
        .map((outcome) => outcome.who)
    );
    for (const id of moved) {
      const person = await store.load(id);
      if (person !== undefined)
        await reflect(person, {
          ask,
          store,
          now: clock.now(),
          name: who.name,
        }).catch((error: unknown) =>
          log.event(stream, { reflect: id, error: String(error) })
        );
    }
    return outcomes;
  };
  return {
    store,
    who,
    ask,
    authorOf,
    appraise,
    section: async (people, run) => {
      const here = shown(people, who);
      const records = new Map<string, Person>();
      for (const { id } of here) {
        const person = await store.load(id);
        if (person !== undefined) records.set(id, person);
      }
      // The log says who a run was shown, never what.
      if (here.length > 0)
        await log.event(stream, { card: run, who: here.map(({ id }) => id) });
      return section(here, records, clock.now(), who);
    },
    observe: async ({ where, messages, context, present, unproven }) => {
      const people = messages.filter(({ sender_id }) =>
        isPerson(sender_id, who)
      );
      const latest = new Map<string, Said>();
      for (const message of people) {
        const before = latest.get(message.sender_id);
        if (before === undefined || byTime(atOf(message), atOf(before)) >= 0)
          latest.set(message.sender_id, message);
      }
      for (const [id, message] of latest) {
        // An unproven sender's name is only their claim: the record keeps its own.
        await store.update(
          id,
          unproven === true ? '' : nameOf(message.from),
          (person) => touched(person, atOf(message).at)
        );
        await log.event(stream, { seen: id, where });
      }
      const at = clock.now().toString();
      for (const id of present ?? []) {
        if (latest.has(id) || !isPerson(id, who)) continue;
        await store.update(id, '', (person) => touched(person, at));
        await log.event(stream, { seen: id, where });
      }
      if (unproven === true || !worthAppraising(people)) return [];
      return appraise(messages, context ?? (await recent(where)));
    },
  };
};

/**
 * What other areas get. Neither function throws or holds anything up: a
 * broken record costs the card, never the reply, and a failed appraisal
 * costs a memory, never the conversation.
 */
export const peoplePort = (
  keeping: Pick<Keeping, 'section' | 'observe'>,
  { log, stream }: { readonly log: Pick<Log, 'event'>; readonly stream: string }
): People => ({
  cards: (ids, purpose, options) =>
    keeping
      .section(
        ids.map((id) => ({
          id,
          scope: options?.alone === true ? 'private' : 'shared',
        })),
        purpose
      )
      .catch(async (error: unknown) => {
        await log.event(stream, { card: purpose, error: String(error) });
        return '';
      }),
  appraise: ({ channelId, messages, context, unproven }) => {
    void keeping
      .observe({
        where: channelId,
        messages,
        ...(context === undefined ? {} : { context }),
        ...(unproven === undefined ? {} : { unproven }),
      })
      .catch((error: unknown) =>
        log.event(stream, { appraise: channelId, error: String(error) })
      );
  },
});
