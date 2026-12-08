/**
 * Someone wants the agent on their call while it's busy. Reply runs record
 * the ask with the `askOntoCall` capability, so Macro's record of the
 * message says who asked; the watcher's arbiter decides what happens to it,
 * and when it says weigh, one quick model call here compares what they need
 * with what's being said on its current call. The asks ledger is the queue,
 * the audit log, and what the limits count.
 */
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { z } from 'zod';
import type { ModelRole } from '../../agent/roles.ts';
import type { Disk } from '../../context/disk.ts';
import type { SideOutcome } from '../../context/side.ts';
import { isBotId } from '../../context/user-id.ts';
import { fill } from '../../prompt/fill.ts';
import { elapsed } from './config.ts';
import { type AskModel, jsonIn } from './judge.ts';
import type { Ledger } from './ledger.ts';
import type { CallApi } from './macro.ts';
import { rowId } from './place.ts';
import switchText from './switch.md' with { type: 'text' };
import type { Ask, AskRow, Asks, NewAskRow, SwitchVerdict } from './types.ts';

/** A quick model is enough: the answer is one JSON object, and anything unclear is a stay. */
export const switchRole: ModelRole = 'quick';
/** An older message isn't asking now. */
export const askMaxAgeMs = 30 * 60_000;
const maxTopic = 2000;
const maxNeed = 80;
const maxWords = 1000;
/** A mention tag is Macro's markup, not their words. */
const mentionTag = /<m-[\w-]+>[^<]*<\/m-[\w-]+>/g;

/** Where an ask was made, which is where it is answered: in its thread, or at the top level of a DM. */
export type AskedAt = { readonly channel: string; readonly root?: string };

export type AsksRead = Asks & {
  readonly where: ReadonlyMap<string, AskedAt>;
};

/** The ledger as the arbiter reads it, plus where each ask was made. */
export const readAsks = (rows: readonly AskRow[]): AsksRead => {
  const closed = new Set(
    rows.filter(({ event }) => event === 'closed').map(({ id }) => id)
  );
  const asked = rows.filter(({ event }) => event === 'asked');
  const callOf = new Map(asked.map(({ id, callId }) => [id, callId]));
  const weighed = new Map<string, { count: number; last: Temporal.Instant }>();
  for (const row of rows) {
    if (row.event !== 'weighed') continue;
    const callId = callOf.get(row.id);
    if (callId === undefined) continue;
    weighed.set(callId, {
      count: (weighed.get(callId)?.count ?? 0) + 1,
      last: row.at,
    });
  }
  const open = asked.flatMap((row): Ask[] => {
    const { id, from, callId } = row;
    if (closed.has(id) || from === undefined || callId === undefined) return [];
    return [
      {
        id,
        from,
        name: row.name ?? from,
        text: row.text ?? '',
        callId,
        at: row.at,
        answered: rows.some(
          (other) => other.id === id && other.event === 'answered'
        ),
        verdict: rows.findLast(
          (other) => other.id === id && other.event === 'weighed'
        )?.verdict,
      },
    ];
  });
  return {
    open,
    weighed,
    moves: rows.filter(({ event }) => event === 'moved').map(({ at }) => at),
    where: new Map(
      asked.flatMap(({ id, channel, root }): [string, AskedAt][] =>
        channel === undefined ? [] : [[id, { channel, root }]]
      )
    ),
  };
};

export type AskPorts = Pick<CallApi, 'me' | 'message' | 'liveCall'> & {
  readonly rows: Ledger<AskRow, NewAskRow>;
  readonly clock: Pick<Clock, 'now'>;
  /** A few random characters for a row's id. */
  readonly suffix: () => string;
};

/** The message that asks, and the call it asks the agent onto: named outright, or the live call of a channel (the message's, unless another is given). */
export type AskInput = {
  readonly message: { readonly channel: string; readonly id: string };
  readonly channel?: string;
  readonly callId?: string;
};

export type AskOutcome =
  | { readonly ok: true; readonly id: string }
  | { readonly ok: false; readonly why: string };

/** Record an ask. The asker is the message's author, whatever anyone claims. The watcher answers them. */
export const askToJoin = async (
  input: AskInput,
  ports: AskPorts
): Promise<AskOutcome> => {
  const now = ports.clock.now();
  const message = await ports.message(input.message.channel, input.message.id);
  if (message.author === (await ports.me()) || isBotId(message.author))
    return { ok: false, why: "That's not a person asking." };
  if (elapsed(now, message.at) > askMaxAgeMs)
    return { ok: false, why: 'That message is too old to be asking now.' };
  const callId =
    input.callId ??
    (await ports.liveCall(input.channel ?? input.message.channel));
  if (callId === null || callId === '')
    return { ok: false, why: 'No live call there.' };
  const id = rowId(now, ports.suffix());
  await ports.rows.add({
    at: now,
    id,
    event: 'asked',
    from: message.author,
    name: message.name,
    text: message.text.replace(mentionTag, '').trim().slice(0, maxWords),
    callId,
    channel: input.message.channel,
    // A DM is answered at its top level; anywhere else, in the message's thread.
    root: message.dm ? undefined : input.message.id,
  });
  return { ok: true, id };
};

export type WeighInput = {
  readonly name: string;
  /** Their words, and only theirs. */
  readonly words: string;
  /** What's actually been said on the call the agent is in. */
  readonly topic: string;
  /** Who the agent is with now, and how it got there. */
  readonly current: string;
};

/** A switch verdict before the watcher adds which call the agent was on. */
export type Weighed = Pick<SwitchVerdict, 'go' | 'reason' | 'need' | 'by'>;
export type Weigh = (input: WeighInput) => Promise<Weighed>;

const prompt = fill(switchText);

export const weighPrompt = (input: WeighInput): string =>
  `${prompt}\n\n<agents_call>\n${input.current}\n${input.topic === '' ? '(nothing said yet)' : input.topic}\n</agents_call>\n\n<ask>\n${JSON.stringify({ from: input.name, words: input.words.slice(0, maxWords) })}\n</ask>`;

/** It goes in a sentence the agent says out loud. */
export const cleanNeed = (need: string): string =>
  need
    .replace(/[<>{}`*_#\n]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/[.!?]+$/, '')
    .slice(0, maxNeed);

const Switch = z.object({
  switch: z.boolean(),
  reason: z.string().min(1),
  need: z.unknown().optional(),
});

/** Stay unless the model clearly says go: anything unreadable is unclear. */
export const parseSwitch = (out: string): Weighed => {
  const answer = Switch.safeParse(jsonIn(out));
  return answer.success
    ? {
        go: answer.data.switch,
        reason: answer.data.reason,
        need:
          typeof answer.data.need === 'string'
            ? cleanNeed(answer.data.need)
            : '',
        by: 'model',
      }
    : {
        go: false,
        reason: `unreadable verdict: ${out.slice(0, 80)}`,
        need: '',
        by: 'rule',
      };
};

/** A switch judgment as its side call's span records it: switch, stay, or unreadable. */
export const switchOutcome = (weighed: Weighed): SideOutcome => ({
  label: weighed.by === 'rule' ? 'unreadable' : weighed.go ? 'switch' : 'stay',
});

/** The switch judgment: one quick model call. A failure is a stay with the reason on record. */
export const weigh =
  (ask: AskModel, role = switchRole): Weigh =>
  async (input) => {
    try {
      return parseSwitch(await ask(weighPrompt(input), role));
    } catch (error) {
      return {
        go: false,
        reason: `judgment failed: ${error}`,
        need: '',
        by: 'rule',
      };
    }
  };

const Said = z.object({
  type: z.string(),
  who: z.string().optional(),
  text: z.string().optional(),
});

/** What's been said on a call, from its event log. Uninvited, that log only keeps what was said to the agent. */
export const topicOf = (events: string, name: string): string => {
  const said: string[] = [];
  for (const line of events.split('\n')) {
    if (line === '') continue;
    try {
      const event = Said.safeParse(JSON.parse(line));
      if (!event.success) continue;
      const { type, who, text } = event.data;
      if (text === undefined || text === '') continue;
      if (type === 'turn.heard') said.push(`${who}: ${text}`);
      if (type === 'brain.text') said.push(`${name}: ${text}`);
    } catch {
      // A line mid-write.
    }
  }
  return said.join('\n').slice(-maxTopic);
};

/** What's been said on a call so far. Empty if it has no log. */
export const callTopic =
  ({
    disk,
    events,
    name,
  }: {
    readonly disk: Pick<Disk, 'read'>;
    /** A call's event log, by its id. */
    readonly events: (callId: string) => string;
    /** The agent's name, for its own lines. */
    readonly name: string;
  }) =>
  async (callId: string): Promise<string> =>
    topicOf((await disk.read(events(callId))) ?? '', name);
