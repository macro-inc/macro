/**
 * Two agents on one call take turns over the room's data channel, not by
 * listening for silence, and each thinks while the other speaks. A reply's
 * text goes out as soon as the brain has finished it (`text`), while it is
 * still playing; `end` follows once it has played. The other agent answers
 * the text at once and holds its answer's audio until that `end`, so it
 * starts speaking as the first stops: no end-of-speech wait, no
 * speech-to-text, no thinking in silence, and never over the other. Only in
 * a room of agents that all speak it; with a person on the call, turns are
 * LiveKit's as always.
 */
import { z } from 'zod';

/** The room's data topic the turns go on. */
export const peerTopic = 'macro.call.turn';
/** The participant attribute Macro sets on a program's token, and its value for an agent account. */
export const programAttribute = 'macro.program';
export const agentProgram = 'agent';
/** On a call with only agents, the call ends after this. */
export const agentCallMs = 10 * 60_000;
/** What one turn can carry. Longer is cut, never refused. */
export const mostTurnChars = 4000;
/** The longest an answer is held for the other's `end`: a peer that never sends it can't silence the agent. */
export const mostHoldMs = 60_000;

/**
 * One message about a turn. `text`: what the speaker will say, sent as its
 * brain finishes, with its number `n` and the number of the other's last
 * text it had when it began (`heard`), and whether it is done with the call.
 * `end`: turn `n` has finished playing.
 */
export const PeerTurn = z.discriminatedUnion('type', [
  z.object({
    v: z.literal(2),
    type: z.literal('text'),
    n: z.number().int(),
    heard: z.number().int(),
    text: z.string(),
    done: z.boolean().optional(),
  }),
  z.object({
    v: z.literal(2),
    type: z.literal('end'),
    n: z.number().int(),
    done: z.boolean().optional(),
  }),
]);
export type PeerTurn = z.infer<typeof PeerTurn>;
export type PeerText = Extract<PeerTurn, { readonly type: 'text' }>;

const encode = (turn: PeerTurn): Uint8Array =>
  new TextEncoder().encode(JSON.stringify(turn));

/** A reply's text, as soon as the brain has finished it. */
export const encodeText = ({
  n,
  heard,
  text,
  done,
}: {
  readonly n: number;
  readonly heard: number;
  readonly text: string;
  readonly done: boolean;
}): Uint8Array =>
  encode({
    v: 2,
    type: 'text',
    n,
    heard,
    text: text.slice(0, mostTurnChars),
    ...(done ? { done } : {}),
  });

/** Turn `n` has played. */
export const encodeEnd = (n: number, done: boolean): Uint8Array =>
  encode({ v: 2, type: 'end', n, ...(done ? { done } : {}) });

/** A turn from the data channel, or undefined for anything else. */
export const decodeTurn = (payload: Uint8Array): PeerTurn | undefined => {
  try {
    const parsed = PeerTurn.safeParse(
      JSON.parse(new TextDecoder().decode(payload))
    );
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
};

/** Whether a participant's attributes say it is an agent account. */
export const isAgent = (
  attributes: Readonly<Record<string, string>> | undefined
): boolean => attributes?.[programAttribute] === agentProgram;

/** Someone else in the room. `service`: the call's own machinery (its transcription agent, a recorder), never part of the conversation. */
export type Other = {
  readonly identity: string;
  readonly agent: boolean;
  readonly service?: boolean;
};

/** Who takes part in the conversation: everyone but the call's own services. */
export const talking = (others: readonly Other[]): readonly Other[] =>
  others.filter(({ service }) => service !== true);

/** Whether turns go by the data channel: everyone else talking here is an agent that has sent one. */
export const peerTurns = (
  others: readonly Other[],
  speaking: ReadonlySet<string>
): boolean => {
  const here = talking(others);
  return (
    here.length > 0 &&
    here.every(({ identity, agent }) => agent && speaking.has(identity))
  );
};

/**
 * A peer finished a turn. Free: answer it. Mid-reply, the two collided, and
 * one side must give way or both answer stale lines: the higher identity
 * stops its own reply and answers; the lower keeps talking, and the peer's
 * line is context for its next turn. The peer decides the same way, so
 * exactly one of them answers.
 */
export type Collision = 'answer' | 'yield' | 'keep';
export const collide = (me: string, from: string, busy: boolean): Collision => {
  if (!busy) return 'answer';
  return me > from ? 'yield' : 'keep';
};

/** Where the agent's own turn stands when another agent's text comes. */
export type Own = {
  /** How many texts the agent has sent. */
  readonly sent: number;
  /** A reply of its own is being thought of, its text not sent yet. */
  readonly thinking: boolean;
  /** Its reply's text is sent and the reply is still playing. */
  readonly speaking: boolean;
};

/**
 * What to do with another agent's text. `answer`: think now, and hold the
 * audio until its `end`. `after`: the agent is still playing the reply that
 * text answers; answer once it has played. A text that was begun before the
 * other had the agent's latest one crossed it: that is a collision
 * (`collide`). `none`: nothing to answer (empty, or it is done with the call).
 */
export type OnText = 'answer' | 'after' | 'yield' | 'keep' | 'none';
export const onText = (
  me: string,
  from: string,
  turn: Pick<PeerText, 'heard' | 'text' | 'done'>,
  own: Own
): OnText => {
  if (turn.done === true || turn.text.trim() === '') return 'none';
  const crossed = turn.heard < own.sent;
  if (own.thinking || (crossed && own.speaking))
    return collide(me, from, true) === 'yield' ? 'yield' : 'keep';
  return own.speaking ? 'after' : 'answer';
};

/**
 * Once the agent's reply has played, what it answers next: a text that came
 * while it played (`after`), or, if the reply was cut off, the text a
 * collision set aside for it (`kept`), so the other's line is never left
 * unanswered by both.
 */
export const answerNext = <Line>(
  after: Line | undefined,
  kept: Line | undefined,
  interrupted: boolean
): Line | undefined => after ?? (interrupted ? kept : undefined);

/**
 * An answer's audio, held until `open`: its frames are read from the start,
 * so speech is synthesized while it waits, and none is let out before the
 * other agent's reply has played. LiveKit's own pause can't hold it: a reply
 * that can't be interrupted resumes the output before it plays.
 */
export const heldUntil = <Frame>(
  frames: ReadableStream<Frame>,
  open: Promise<void>
): ReadableStream<Frame> => {
  const reader = frames.getReader();
  const queue: Frame[] = [];
  let ended = false;
  let failed: { readonly error: unknown } | undefined;
  let wake: (() => void) | undefined;
  const woken = () => {
    const resolve = wake;
    wake = undefined;
    resolve?.();
  };
  const filling = (async () => {
    try {
      for (;;) {
        const read = await reader.read();
        if (read.done) break;
        queue.push(read.value);
        woken();
      }
    } catch (error) {
      failed = { error };
    } finally {
      ended = true;
      woken();
    }
  })();
  let opened = false;
  return new ReadableStream<Frame>({
    pull: async (controller) => {
      if (!opened) {
        await open;
        opened = true;
      }
      for (;;) {
        const frame = queue.shift();
        if (frame !== undefined) return controller.enqueue(frame);
        if (failed !== undefined) return controller.error(failed.error);
        if (ended) return controller.close();
        await new Promise<void>((resolve) => {
          wake = resolve;
        });
      }
    },
    cancel: async (reason) => {
      await reader.cancel(reason);
      await filling;
    },
  });
};

/** What LiveKit measured about one answered turn, as a turn span's fields, in milliseconds. */
export type TurnTimes = {
  /** The line ended (their speech, or their reply's playout) until the agent's first audio. */
  readonly e2e?: number;
  /** Their speech ended until the final transcript. */
  readonly transcription?: number;
  /** Their speech ended until the turn was committed. */
  readonly endOfTurn?: number;
  /** The brain's first text. */
  readonly ttft?: number;
  /** Text in to first audio out, in the TTS. */
  readonly ttsTtfb?: number;
};

/** What LiveKit measures on a chat message, in seconds (its `MetricsReport`). */
export type Measured = {
  readonly stoppedSpeakingAt?: number;
  readonly transcriptionDelay?: number;
  readonly endOfTurnDelay?: number;
  readonly llmNodeTtft?: number;
  readonly ttsNodeTtfb?: number;
  readonly e2eLatency?: number;
};

const seconds = (value: number | undefined): number | undefined =>
  value !== undefined && Number.isFinite(value)
    ? Math.round(value * 1000)
    : undefined;

/** LiveKit's per-message metrics (seconds) as turn times. */
export const turnTimes = (
  user: Measured | undefined,
  agent: Measured | undefined
): TurnTimes => ({
  e2e: seconds(agent?.e2eLatency),
  transcription: seconds(user?.transcriptionDelay),
  endOfTurn: seconds(user?.endOfTurnDelay),
  ttft: seconds(agent?.llmNodeTtft),
  ttsTtfb: seconds(agent?.ttsNodeTtfb),
});
