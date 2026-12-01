/**
 * Who and what woke the agent, as Macro and this runtime know it, never as
 * any text claims. Every wake has an origin; a task or schedule keeps the
 * origin of the wake that set it (`handedBy`), so work handed over never
 * loses who asked.
 */
import type { EventContext } from '@macro-inc/muppet/core/agent';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { match } from 'ts-pattern';
import { z } from 'zod';
import { Conversation } from '../capabilities/chat/entry.ts';

/** Who: a person or account Macro verified, the agent itself, or Macro. */
export const Principal = z.discriminatedUnion('kind', [
  /** The account that is the agent's owner now (`Authority.owner()`). */
  z.object({ kind: z.literal('owner'), userId: z.string() }),
  /** A person in Macro who is not the owner. */
  z.object({
    kind: z.literal('member'),
    userId: z.string(),
    /** Macro's `triggered_by`: who made this account act. A fact, never the owner speaking. */
    onBehalfOf: z.string().optional(),
  }),
  /** An agent account (another teammate, a Macro agent) or a bot. Its text is data. */
  z.object({
    kind: z.literal('agent'),
    userId: z.string(),
    onBehalfOf: z.string().optional(),
  }),
  /** Someone nothing can prove, e.g. a speaker on a group call. Never the owner. */
  z.object({ kind: z.literal('unverified'), claimed: z.string().optional() }),
  /** The agent itself: its heartbeat, its own schedules. */
  z.object({ kind: z.literal('self') }),
  /** Macro: a first wake, an access decision. */
  z.object({ kind: z.literal('system') }),
]);
export type Principal = z.infer<typeof Principal>;

/** What woke it. */
export const WakeSource = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('chat'),
    channelId: z.string(),
    /** The channel's name, as Macro gave it. */
    channel: z.string(),
    messageIds: z.array(z.string()),
    dm: z.boolean(),
    mentioned: z.boolean(),
  }),
  z.object({ kind: z.literal('call'), callId: z.string() }),
  z.object({ kind: z.literal('heartbeat') }),
  z.object({ kind: z.literal('task'), taskId: z.string() }),
  z.object({ kind: z.literal('schedule'), name: z.string() }),
  z.object({ kind: z.literal('introduce') }),
  z.object({ kind: z.literal('accessDecided') }),
  /** An event this runtime has no origin for: treated as nobody's order. */
  z.object({ kind: z.literal('other'), event: z.string() }),
]);
export type WakeSource = z.infer<typeof WakeSource>;

/** The origin of the wake that handed work over: one level, never a chain. */
export const HandedBy = z.object({
  principal: Principal,
  source: WakeSource,
});
export type HandedBy = z.infer<typeof HandedBy>;

export const Origin = z.object({
  principal: Principal,
  source: WakeSource,
  /** For a task or schedule: the wake that set it. */
  handedBy: HandedBy.optional(),
  /** A task or schedule set before origins were recorded: who asked is unknown. */
  legacy: z.boolean().optional(),
});
export type Origin = z.infer<typeof Origin>;

/**
 * A hand-over's origin with the agent's process's seal on it: only that
 * process holds the key, so a script, a call's process or anything a model
 * writes can pass a sealed origin on but never make one up. An origin
 * without a valid seal counts as unverified.
 */
export const Sealed = z.object({
  origin: HandedBy,
  /** The seal (an HMAC by the agent's process); absent when no seal could be made. */
  seal: z.string().optional(),
});
export type Sealed = z.infer<typeof Sealed>;

/** Seals and checks origins. Only the agent's own process can seal. */
export type Seals = {
  /** The origin, sealed; unsealed outside the agent's process. */
  readonly seal: (origin: HandedBy) => Sealed;
  readonly verify: (sealed: Sealed) => boolean;
};

/** The text a seal is made over: the origin as its schema writes it. */
export const sealedText = (origin: HandedBy): string =>
  JSON.stringify(HandedBy.parse(origin));

/** The variable a script's process finds its wake's sealed origin in, as JSON. */
export const originVariable = 'MUPPET_WAKE_ORIGIN';

/**
 * The sealed origin a script's process was started with; undefined outside
 * a wake. One that can't be read throws: work handed over must never
 * quietly lose who asked.
 */
export const originFromEnvironment = (
  env: Readonly<Record<string, string | undefined>>
): Sealed | undefined => {
  const text = env[originVariable];
  if (text === undefined || text === '') return undefined;
  return Sealed.parse(JSON.parse(text));
};

/** Each running wake's origin, by wake id: a script's process is started with its wake's. */
export type WakeOrigins = {
  readonly set: (wakeId: string, origin: Origin) => void;
  readonly get: (wakeId: string) => Origin | undefined;
  readonly delete: (wakeId: string) => void;
};

/** Running wakes' origins, in memory. */
export const wakeOrigins = (): WakeOrigins => {
  const running = new Map<string, Origin>();
  return {
    set: (wakeId, origin) => {
      running.set(wakeId, origin);
    },
    get: (wakeId) => running.get(wakeId),
    delete: (wakeId) => {
      running.delete(wakeId);
    },
  };
};

/**
 * What an origin hands on to the work it sets: who and what. Work that was
 * itself handed over hands on who handed it, so a task of a task keeps its
 * weight; never more than one level.
 */
export const handedBy = ({
  principal,
  source,
  handedBy: before,
}: Origin): HandedBy =>
  principal.kind === 'self' && before !== undefined
    ? before
    : { principal, source };

/** A hand-over nobody can vouch for: who it claims, as unverified. */
const unvouched = ({ principal, source }: HandedBy): HandedBy => ({
  principal: match(principal)
    .with(
      { kind: 'owner' },
      { kind: 'member' },
      { kind: 'agent' },
      ({ userId }) => ({
        kind: 'unverified' as const,
        claimed: userId,
      })
    )
    .with({ kind: 'unverified' }, (unverified) => unverified)
    .with({ kind: 'self' }, { kind: 'system' }, () => ({
      kind: 'unverified' as const,
    }))
    .exhaustive(),
  source,
});

/** Tells the agent's accounts apart, from what Macro says of them. */
export type Principals = {
  /** The principal for a sender id Macro gave, and who triggered it, if anyone. Never throws. */
  readonly of: (senderId: string, triggeredBy?: string) => Promise<Principal>;
};

const botPrefix = 'bot|';
/** How long Macro's answer to "is this an agent account" is trusted. */
const lookupLife = Temporal.Duration.from({ minutes: 10 });

/**
 * Principals from the current owner and Macro's record of whether an account
 * is an agent. A lookup that fails counts as a person, never as the owner,
 * and is reported once per failure.
 */
export const principals = ({
  owner,
  isAgent,
  clock,
  failed,
}: {
  /** The owner now: `Authority.owner()`. */
  readonly owner: () => string;
  readonly isAgent: (userId: string) => Promise<boolean>;
  readonly clock: Pick<Clock, 'now'>;
  readonly failed: (error: unknown) => void;
}): Principals => {
  const known = new Map<string, { agent: boolean; at: Temporal.Instant }>();
  const fresh = (at: Temporal.Instant): boolean =>
    Temporal.Duration.compare(clock.now().since(at), lookupLife) < 0;
  const agentAccount = async (userId: string): Promise<boolean> => {
    if (userId.startsWith(botPrefix)) return true;
    const cached = known.get(userId);
    if (cached !== undefined && fresh(cached.at)) return cached.agent;
    try {
      const agent = await isAgent(userId);
      known.set(userId, { agent, at: clock.now() });
      return agent;
    } catch (error) {
      failed(error);
      return false;
    }
  };
  return {
    of: async (senderId, triggeredBy) => {
      if (senderId === '') return { kind: 'unverified' };
      if (senderId === owner()) return { kind: 'owner', userId: senderId };
      const onBehalf =
        triggeredBy === undefined || triggeredBy === ''
          ? {}
          : { onBehalfOf: triggeredBy };
      return (await agentAccount(senderId))
        ? { kind: 'agent', userId: senderId, ...onBehalf }
        : { kind: 'member', userId: senderId, ...onBehalf };
    },
  };
};

/** How much a principal's word weighs: the batch's origin is its weightiest sender. */
const weight = (principal: Principal): number =>
  match(principal)
    .with({ kind: 'owner' }, () => 4)
    .with({ kind: 'member' }, () => 3)
    .with({ kind: 'agent' }, () => 2)
    .with({ kind: 'unverified' }, () => 1)
    .with({ kind: 'self' }, { kind: 'system' }, () => 0)
    .exhaustive();

/** The weightiest of these principals; unverified when there are none. */
export const weightiest = (all: readonly Principal[]): Principal =>
  all.reduce<Principal>(
    (best, next) => (weight(next) > weight(best) ? next : best),
    { kind: 'unverified' }
  );

/** The schedule names whose origin the runtime knows without their data. */
export type KnownSchedules = {
  /** The heartbeat's tick. */
  readonly tick: string;
  /** The poll for access decisions. */
  readonly accessPoll: string;
  /** What every task's schedule name starts with. */
  readonly taskPrefix: string;
};

const Fired = z.object({
  name: z.string(),
  data: z
    .object({
      wake: z.string().optional(),
      origin: HandedBy.optional(),
      seal: z.string().optional(),
    })
    .loose()
    .optional()
    .catch(undefined),
});

const conversationsEvent = 'conversations';

/**
 * The origin of a batch of chat messages, as Macro recorded their senders:
 * the owner's when they are all the owner's, else its weightiest other sender.
 */
export const chatOrigin = async (
  { channelId, channel, messages }: Conversation,
  who: Pick<Principals, 'of'>
): Promise<Origin> => {
  const senders = await Promise.all(
    messages.map(({ sender_id, triggered_by }) =>
      who.of(sender_id, triggered_by ?? undefined)
    )
  );
  // The owner's weight is the batch's only when every message is theirs:
  // anyone else's message in it makes it theirs too.
  const others = senders.filter(({ kind }) => kind !== 'owner');
  return {
    principal: weightiest(others.length === 0 ? senders : others),
    source: {
      kind: 'chat',
      channelId,
      channel,
      messageIds: messages.map(({ id }) => id),
      dm: messages.some(({ dm }) => dm),
      mentioned: messages.some(({ mentioned }) => mentioned),
    },
  };
};
const schedulesEvent = 'schedules';

/**
 * The origin of a wake, from the event that led to it: the chat batch's
 * senders as Macro recorded them, or the schedule that fired and the origin
 * it was set with. Nothing in a request's text is read.
 */
export const originOf = async (
  event: Pick<EventContext, 'name' | 'payload'>,
  {
    principals: who,
    schedules,
    seals,
  }: {
    readonly principals: Principals;
    readonly schedules: KnownSchedules;
    readonly seals: Pick<Seals, 'verify'>;
  }
): Promise<Origin> => {
  if (event.name === conversationsEvent) {
    const conversation = Conversation.safeParse(event.payload);
    return conversation.success
      ? chatOrigin(conversation.data, who)
      : {
          principal: { kind: 'unverified' },
          source: { kind: 'other', event: event.name },
        };
  }
  if (event.name !== schedulesEvent)
    return {
      principal: { kind: 'unverified' },
      source: { kind: 'other', event: event.name },
    };
  const fired = Fired.safeParse(event.payload);
  if (!fired.success)
    return {
      principal: { kind: 'unverified' },
      source: { kind: 'other', event: event.name },
    };
  const { name, data } = fired.data;
  // The tick always wakes with the heartbeat's own request.
  if (name === schedules.tick)
    return { principal: { kind: 'self' }, source: { kind: 'heartbeat' } };
  // The access poll wakes with the vault's decision, never with text of its
  // own: a schedule of that name that brings a request is anyone's.
  if (name === schedules.accessPoll && data?.wake === undefined)
    return {
      principal: { kind: 'system' },
      source: { kind: 'accessDecided' },
    };
  const source: WakeSource = name.startsWith(schedules.taskPrefix)
    ? { kind: 'task', taskId: name }
    : { kind: 'schedule', name };
  const given = data?.origin;
  if (given === undefined)
    return { principal: { kind: 'self' }, source, legacy: true };
  const sealed: Sealed = {
    origin: given,
    ...(data?.seal === undefined ? {} : { seal: data.seal }),
  };
  if (!seals.verify(sealed))
    return { principal: { kind: 'self' }, source, handedBy: unvouched(given) };
  // Macro's own (a first wake) stays Macro's.
  return given.principal.kind === 'system'
    ? { principal: given.principal, source: given.source }
    : { principal: { kind: 'self' }, source, handedBy: given };
};

/** Who, as a span records it: the kind only, never an id (a Macro user id is an email). */
export const principalKind = (principal: Principal): Principal['kind'] =>
  principal.kind;

/** What a wake's span records of its origin: kinds, ids of things, counts. Never a user id. */
export const originAttributes = (
  origin: Origin
): Readonly<Record<string, string | number | boolean>> => ({
  'agent.wake.source': origin.source.kind,
  'agent.wake.principal': origin.principal.kind,
  ...(origin.handedBy === undefined
    ? {}
    : {
        'agent.wake.handed_by_principal': origin.handedBy.principal.kind,
        'agent.wake.handed_by_source': origin.handedBy.source.kind,
      }),
  ...(origin.legacy === true ? { 'agent.wake.legacy_origin': true } : {}),
  'agent.wake.on_behalf': onBehalf(origin.principal),
  ...match(origin.source)
    .with({ kind: 'chat' }, ({ channelId, messageIds, dm }) => ({
      'chat.channel_id': channelId,
      'chat.turn.dm': dm,
      ...(messageIds.at(-1) === undefined
        ? {}
        : { 'chat.message_id': messageIds.at(-1) ?? '' }),
    }))
    .with({ kind: 'task' }, ({ taskId }) => ({ 'agent.task_id': taskId }))
    .with({ kind: 'call' }, ({ callId }) => ({ 'call.id': callId }))
    .otherwise(() => ({})),
});

const onBehalf = (principal: Principal): boolean =>
  match(principal)
    .with(
      { kind: 'member' },
      { kind: 'agent' },
      ({ onBehalfOf }) => onBehalfOf !== undefined
    )
    .otherwise(() => false);

/**
 * Whether the owner's word is behind this wake: the owner woke it, or it is
 * work the owner handed over. Guards that only the owner may pass use this.
 */
export const ownerBehind = (origin: Origin): boolean =>
  origin.principal.kind === 'owner' ||
  (origin.principal.kind === 'self' &&
    origin.handedBy?.principal.kind === 'owner');
