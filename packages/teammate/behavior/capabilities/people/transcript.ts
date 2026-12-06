/**
 * Turning a call's event log into what the appraiser reads, and skipping
 * batches with nothing in them. Pure.
 */
import { z } from 'zod';
import type { Said } from './appraise.ts';
import { isPerson, type Who } from './rules.ts';

/** One line of a call's event log: who was heard, or what the agent said. */
export const CallEvent = z.object({
  t: z.number(),
  type: z.string(),
  who: z.string().optional(),
  text: z.string().optional(),
  /** `ear`: heard by that person's own listener, on their own audio. */
  by: z.string().optional(),
});
export type CallEvent = z.infer<typeof CallEvent>;

const heardType = 'turn.heard';
const spokenType = 'brain.text';
const ear = 'ear';
/** A long call is read from its end: what was said last is what is remembered. */
const maxHeard = 200;
const maxSpoken = 100;
const worthCharacters = 20;

/**
 * What a call showed: everyone heard (`present`, each seen), the lines read
 * for what they did, under who said them, and the agent's own lines as
 * context. On a 1:1 call every line is the one person's, and private. On a
 * group call only a line a person's own listener heard on their own audio is
 * read: the main session's lines are tagged with whoever it is linked to as
 * the turn ends, which a hand-over or someone leaving can make the wrong
 * person (calls/DESIGN.md, "Hearing a group"), and a wrong name on a memory
 * is worse than none. Undefined when no person was heard.
 */
export const callSaid = (
  events: readonly CallEvent[],
  callId: string,
  at: string,
  who: Pick<Who, 'me' | 'name'>
):
  | {
      readonly present: readonly string[];
      readonly messages: readonly Said[];
      readonly context: readonly Said[];
    }
  | undefined => {
  const heard = events.flatMap((event) =>
    event.type === heardType &&
    event.text !== undefined &&
    event.text !== '' &&
    isPerson(event.who, who)
      ? [
          {
            t: event.t,
            who: event.who,
            text: event.text,
            ear: event.by === ear,
          },
        ]
      : []
  );
  if (heard.length === 0) return undefined;
  const present = [...new Set(heard.map((turn) => turn.who))];
  const alone = present.length === 1;
  return {
    present,
    messages: heard
      .filter((turn) => alone || turn.ear)
      .slice(-maxHeard)
      .map(({ t, who: speaker, text }) => ({
        id: `${callId}:${t}`,
        sender_id: speaker,
        from: speaker,
        at,
        text,
        dm: alone,
      })),
    context: events
      .flatMap(({ type, t, text }) =>
        type === spokenType && text !== undefined && text !== ''
          ? [{ t, text }]
          : []
      )
      .slice(-maxSpoken)
      .map(({ t, text }) => ({
        id: `${callId}:${t}`,
        sender_id: '',
        from: who.name,
        at,
        text,
        dm: alone,
      })),
  };
};

/** "ok", "thanks", and reactions aren't worth a model call. */
export const worthAppraising = (
  messages: readonly Pick<Said, 'text'>[]
): boolean =>
  messages.reduce((sum, { text }) => sum + text.trim().length, 0) >=
  worthCharacters;
