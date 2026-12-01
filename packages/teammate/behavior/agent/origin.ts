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
import { jobBound, scheduleBound } from '../context/bounds.ts';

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
  /**
   * Macro itself, the teammate's maker: a first wake, an access decision, an
   * emergency notice. It outranks the owner's words, and only the runtime
   * says it: no text in chat, mail or a page can be Macro.
   */
  z.object({ kind: z.literal('macro') }),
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
  /** A notice from Macro to its teammates (an emergency broadcast), by its id. */
  z.object({ kind: z.literal('notice'), noticeId: z.string() }),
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

/**
 * Seals and checks origins. Only the agent's own process can seal. A seal is
 * bound to what it is attached to (`bound`: a job and its request, a
 * schedule and its text), so one copied onto anything else doesn't hold.
 */
export type Seals = {
  /** The origin, sealed for `bound`; unsealed outside the agent's process. */
  readonly seal: (origin: HandedBy, bound: string) => Promise<Sealed>;
  readonly verify: (sealed: Sealed, bound: string) => Promise<boolean>;
};

/** The variable a script's process finds its wake's token in: what it asks the agent's process to seal with. */
export const wakeTokenVariable = 'MUPPET_WAKE_TOKEN';

/**
 * Seals for this process's wake: in a script's process, the agent's process
 * seals the wake's origin (handed on, `handedBy`) for `bound`, asked over the
 * relay with the wake's token; nothing outside a wake.
 */
export type WakeSealer = (bound: string) => Promise<Sealed | undefined>;

/**
 * Each running wake's origin, by wake id: a script's process is started with
 * its wake's. A wake whose event doesn't say whose it is (a job's run, which
 * any change to the job files may start) is told its origin ahead, by its
 * request: the one that asks for that request takes it.
 */
export type WakeOrigins = {
  readonly set: (wakeId: string, origin: Origin) => void;
  readonly delete: (wakeId: string) => void;
  /**
   * The running wake's token: a random secret its scripts' processes are
   * started with, to ask this process to seal for them (`byToken`).
   */
  readonly tokenOf: (wakeId: string) => string | undefined;
  /** The running wake a token is for, if it still runs. */
  readonly byToken: (token: string) => Origin | undefined;
  /** The wake about to ask for `request` is this origin's. */
  readonly expect: (request: string, origin: Origin) => void;
  /** The origin a wake asking for `request` was given ahead, taken once. */
  readonly expected: (request: string) => Origin | undefined;
  /** Drops an origin given ahead that no wake took. */
  readonly forget: (request: string) => void;
};

/**
 * What an origin hands on to the work it sets: who and what. Work that was
 * itself handed over hands on who handed it, so a task of a task keeps its
 * weight; never more than one level. Work set in a Macro wake is the
 * agent's own: Macro's word is never handed on.
 */
export const handedBy = ({
  principal,
  source,
  handedBy: before,
}: Origin): HandedBy =>
  match(principal)
    .with(
      { kind: 'macro' },
      (): HandedBy => ({
        principal: { kind: 'self' },
        source,
      })
    )
    .with({ kind: 'self' }, (): HandedBy => before ?? { principal, source })
    .otherwise((): HandedBy => ({ principal, source }));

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
    .with({ kind: 'self' }, { kind: 'macro' }, () => ({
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
 * is an agent. A lookup that fails counts as unverified, never as the owner,
 * and is reported once per failure.
 */
export const principals = ({
  owner,
  me,
  isAgent,
  clock,
  failed,
}: {
  /** The owner now: `Authority.owner()`. */
  readonly owner: () => string;
  /** The agent's own account: its own messages are its own. */
  readonly me: string;
  readonly isAgent: (userId: string) => Promise<boolean>;
  readonly clock: Pick<Clock, 'now'>;
  readonly failed: (error: unknown) => void;
}): Principals => {
  const known = new Map<string, { agent: boolean; at: Temporal.Instant }>();
  const fresh = (at: Temporal.Instant): boolean =>
    Temporal.Duration.compare(clock.now().since(at), lookupLife) < 0;
  /** Whether it is an agent account; undefined when Macro couldn't say. */
  const agentAccount = async (userId: string): Promise<boolean | undefined> => {
    if (userId.startsWith(botPrefix)) return true;
    const cached = known.get(userId);
    if (cached !== undefined && fresh(cached.at)) return cached.agent;
    try {
      const agent = await isAgent(userId);
      known.set(userId, { agent, at: clock.now() });
      return agent;
    } catch (error) {
      failed(error);
      return undefined;
    }
  };
  return {
    of: async (senderId, triggeredBy) => {
      if (senderId === '') return { kind: 'unverified' };
      if (senderId === owner()) return { kind: 'owner', userId: senderId };
      if (senderId === me) return { kind: 'self' };
      const onBehalf =
        triggeredBy === undefined || triggeredBy === ''
          ? {}
          : { onBehalfOf: triggeredBy };
      // A sender Macro couldn't place weighs least: never more than an agent.
      return match(await agentAccount(senderId))
        .with(
          true,
          (): Principal => ({
            kind: 'agent',
            userId: senderId,
            ...onBehalf,
          })
        )
        .with(
          false,
          (): Principal => ({
            kind: 'member',
            userId: senderId,
            ...onBehalf,
          })
        )
        .with(
          undefined,
          (): Principal => ({
            kind: 'unverified',
            claimed: senderId,
          })
        )
        .exhaustive();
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
    .with({ kind: 'self' }, { kind: 'macro' }, () => 0)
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
  /** A new agent's first wake, the only schedule Macro sets. */
  readonly introduce: string;
};

/**
 * The origin of a wake for something set earlier (a job's run, a schedule's),
 * from the origin it was set with: the wake is the agent's own, handed over
 * by whoever set it, if the runtime sealed that; anyone's if the seal doesn't
 * hold; its own (self, nobody behind it) if nothing was recorded.
 */
export const setOrigin = async (
  source: WakeSource,
  sealed: Sealed | undefined,
  bound: string,
  seals: Pick<Seals, 'verify'>
): Promise<Origin> => {
  if (sealed === undefined) return { principal: { kind: 'self' }, source };
  if (!(await seals.verify(sealed, bound)))
    return {
      principal: { kind: 'self' },
      source,
      handedBy: unvouched(sealed.origin),
    };
  return { principal: { kind: 'self' }, source, handedBy: sealed.origin };
};

/** The origin of a job's run: its own, handed over by whoever set it (`setOrigin`), sealed for this job and request. */
export const jobOrigin = (
  job: { readonly id: string; readonly request: string },
  sealed: Sealed | undefined,
  seals: Pick<Seals, 'verify'>
): Promise<Origin> =>
  setOrigin(
    { kind: 'task', taskId: job.id },
    sealed,
    jobBound(job.id, job.request),
    seals
  );

/** Where the sealed origins of what was set earlier are kept: by job id, by schedule name. */
export type OriginStore = {
  readonly save: (key: string, sealed: Sealed) => Promise<void>;
  /** Forgets who set it: a thing set again with nobody behind it has no one's weight. */
  readonly remove: (key: string) => Promise<void>;
  /** The sealed origin, or nothing when none was recorded or it doesn't read. */
  readonly read: (key: string) => Promise<Sealed | undefined>;
};

const Fired = z.object({
  name: z.string(),
  data: z
    .object({ wake: z.string().optional(), ifFile: z.string().optional() })
    .loose()
    .optional(),
});

const conversationsEvent = 'conversations';

/**
 * The event a notice from Macro wakes the agent with: its source is
 * Macro's own stream to the runtime (never chat, mail or a page), so the
 * event alone says it is Macro's.
 */
export const macroNoticeEvent = 'macroNotices';
const MacroNotice = z.object({ noticeId: z.string() });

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
    scheduleOrigins,
  }: {
    readonly principals: Principals;
    readonly schedules: KnownSchedules;
    readonly seals: Pick<Seals, 'verify'>;
    /** Who set each schedule, sealed for its name and text (never in its data, which is committed). */
    readonly scheduleOrigins: Pick<OriginStore, 'read'>;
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
  if (event.name === macroNoticeEvent) {
    const notice = MacroNotice.safeParse(event.payload);
    return notice.success
      ? {
          principal: { kind: 'macro' },
          source: { kind: 'notice', noticeId: notice.data.noticeId },
        }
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
      principal: { kind: 'macro' },
      source: { kind: 'accessDecided' },
    };
  const set = await setOrigin(
    { kind: 'schedule', name },
    await scheduleOrigins.read(name),
    scheduleBound(name, data ?? {}),
    seals
  );
  // Only Macro's own introduction schedule, as Macro sealed it, is Macro's
  // wake (a first wake); nothing else Macro ever handed over carries its word.
  return name === schedules.introduce &&
    set.handedBy?.principal.kind === 'macro' &&
    set.handedBy.source.kind === 'introduce'
    ? { principal: { kind: 'macro' }, source: { kind: 'introduce' } }
    : set;
};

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
    .with({ kind: 'notice' }, ({ noticeId }) => ({
      'agent.notice_id': noticeId,
    }))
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
