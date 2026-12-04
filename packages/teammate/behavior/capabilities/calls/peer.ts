/**
 * Two agents on one call take turns over the room's data channel, not by
 * listening for silence. Each says, as its reply finishes playing, what it
 * said and whether it is done with the call. The other answers that text at
 * once: no end-of-speech wait, no speech-to-text, and a pause between two of
 * its sentences is never a turn. Only in a room of agents that all speak it;
 * with a person on the call, turns are LiveKit's as always.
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

/** One finished turn: what was said, and whether the speaker is done with the call. */
export const PeerTurn = z.object({
  v: z.literal(1),
  type: z.literal('end'),
  text: z.string(),
  done: z.boolean().optional(),
});
export type PeerTurn = z.infer<typeof PeerTurn>;

export const encodeTurn = (text: string, done: boolean): Uint8Array =>
  new TextEncoder().encode(
    JSON.stringify({
      v: 1,
      type: 'end',
      text: text.slice(0, mostTurnChars),
      ...(done ? { done } : {}),
    } satisfies PeerTurn)
  );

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

/** Whether turns go by the data channel: everyone else here is an agent that has sent one. */
export const peerTurns = (
  others: readonly { readonly identity: string; readonly agent: boolean }[],
  speaking: ReadonlySet<string>
): boolean =>
  others.length > 0 &&
  others.every(({ identity, agent }) => agent && speaking.has(identity));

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

/** What LiveKit measured about one answered turn, as a turn span's fields, in milliseconds. */
export type TurnTimes = {
  /** The line ended (their speech, or their data turn) until the agent's first audio. */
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
