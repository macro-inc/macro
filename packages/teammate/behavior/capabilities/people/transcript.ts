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
});
export type CallEvent = z.infer<typeof CallEvent>;

const heardType = 'turn.heard';
const spokenType = 'brain.text';
/** A long call is read from its end: what was said last is what is remembered. */
const maxHeard = 200;
const maxSpoken = 100;
const worthCharacters = 20;

/**
 * What a call showed: every line a person said, under the person who said
 * it, and the agent's own lines as context. A group call too: each line
 * comes from the session linked to one person or that person's own listener,
 * so its speaker is known (calls/DESIGN.md, "Hearing a group"). Private
 * only when it was the agent and one other voice.
 */
export const callSaid = (
  events: readonly CallEvent[],
  callId: string,
  at: string,
  who: Pick<Who, 'me' | 'name'>
):
  | { readonly messages: readonly Said[]; readonly context: readonly Said[] }
  | undefined => {
  const heard = events.flatMap((event) =>
    event.type === heardType &&
    event.text !== undefined &&
    event.text !== '' &&
    isPerson(event.who, who)
      ? [{ t: event.t, who: event.who, text: event.text }]
      : []
  );
  if (heard.length === 0) return undefined;
  const alone = new Set(heard.map((turn) => turn.who)).size === 1;
  return {
    messages: heard.slice(-maxHeard).map(({ t, who: speaker, text }) => ({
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
