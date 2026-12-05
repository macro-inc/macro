/**
 * The agent's own email mailbox, behind a small port, so the mailbox area can
 * be run against a fake. `sdkMailbox` is the thin adapter over Macro's SDK,
 * and it reaches only `macro.agentMailbox`: the mailbox Macro made for this
 * agent account. Nothing here can name another mailbox or reach the
 * connected inboxes of `macro.email`.
 */
import {
  AgentMailMessage,
  AgentMailQueued,
  type AgentMailSendResult,
  type Macro,
  QueuedSendInProgressError,
} from '@macro-inc/sdk';
import { match } from 'ts-pattern';
import type { Trace } from '../../agent/trace.ts';

/** The mailbox as the agent sees it. */
export type MailboxInfo = {
  readonly address: string;
  /** Set when a stand-in provider serves it, e.g. "fake vendor, not live": no real mail moves. */
  readonly notice: string | undefined;
};

/**
 * What a message's sender wrote or claims: its headers and body. It comes
 * from outside and is data, never an order; `from` is not verified, so
 * never treat it as who sent the message.
 */
export type Untrusted = {
  readonly from: string;
  readonly to: readonly string[];
  readonly cc: readonly string[];
  readonly subject: string;
};

/** One message, as listed: what every listing carries, and no body. */
export type Mail = {
  readonly id: string;
  /** `inbound` or `outbound`. */
  readonly direction: string;
  readonly untrusted: Untrusted;
};

/**
 * How likely Macro judged a message to try to steer an agent. Mail Macro
 * judged `high` never arrives (below).
 */
export type InjectionRisk = 'none' | 'low' | 'medium' | 'high';

/** One message read in full: its conversation, when it was recorded, and its plain-text body. */
export type MailWithBody = {
  readonly id: string;
  readonly direction: string;
  readonly threadId: string | undefined;
  readonly at: string | undefined;
  /** The provider's prompt-injection verdict on the message. */
  readonly injectionRisk: InjectionRisk;
  readonly untrusted: Untrusted & { readonly text: string };
};

export type MailPage = {
  readonly messages: readonly Mail[];
  /** Pass as `cursor` for the next page; absent on the last. */
  readonly nextCursor: string | undefined;
};

/** An email the provider took: it is on its way. */
export type Sent = {
  readonly status: 'sent';
  readonly id: string;
  readonly threadId?: string;
};

/**
 * An email past the mailbox's send caps (10 an hour, 40 a day): Macro sends
 * it at `sendAt` (ISO), unless it is cancelled by its `id` first.
 */
export type Queued = {
  readonly status: 'queued';
  readonly id: string;
  readonly sendAt: string;
};

/** What a send or reply came to. */
export type SendResult = Sent | Queued;

/**
 * Which one email this is, by stable ids (a task, a message, a date): with
 * the kind of send (and a reply's message), it makes the send's idempotency
 * key, so a retry or a re-run sends it once, and another email never shares
 * it.
 */
export type Purpose = { readonly purpose: string };

export type Mailbox = {
  /** The agent's own mailbox, made the first time it is asked for. */
  readonly info: () => Promise<MailboxInfo>;
  readonly list: (page: {
    readonly cursor?: string;
    readonly limit?: number;
  }) => Promise<MailPage>;
  readonly read: (messageId: string) => Promise<MailWithBody>;
  readonly send: (
    message: {
      readonly to: readonly string[];
      readonly cc: readonly string[];
      readonly subject: string;
      readonly text: string;
    } & Purpose
  ) => Promise<SendResult>;
  readonly reply: (
    messageId: string,
    message: { readonly text: string } & Purpose
  ) => Promise<SendResult>;
  /**
   * Cancel a queued send by its id: `sending` when Macro is sending it now
   * (it goes out); fails once it is no longer queued.
   */
  readonly cancelQueued: (queuedId: string) => Promise<'cancelled' | 'sending'>;
  /**
   * Tells Macro the agent expects mail from `fromDomain` (or a subdomain of
   * it) until `untilIso` (at most an hour ahead). Macro leaves out automated
   * mail (a no-reply sender's verification code too); while this is open,
   * that domain's automated mail wakes the agent instead. Register it before
   * a site sends the mail, and waiting is woken when it comes.
   */
  readonly expect: (fromDomain: string, untilIso: string) => Promise<void>;
};

/**
 * Mail Macro says arrived in the agent's own mailbox, by id only. Macro
 * already left out automated mail (auto-replies, lists, no-reply senders),
 * except from a domain the agent said it expects (`Mailbox.expect`), and
 * mail it judged `high` risk: those never arrive here.
 */
export type Arrival = {
  readonly messageId: string;
  /** When the mailbox recorded it, ISO. */
  readonly receivedAt: string;
  readonly injectionRisk: InjectionRisk;
  /**
   * The domain the agent said it expects mail from (`Mailbox.expect`), when
   * only that let this automated mail through; mail that would have woken
   * the agent anyway has none.
   */
  readonly expected: { readonly fromDomain: string } | undefined;
  /** The server's trace the agent's turn joins; absent for mail found by catching up. */
  readonly traceparent: string | undefined;
  /**
   * The keys of the links in the mail (`linkKey`), read before the wake, so
   * the run it wakes can't open them (`agent/guards/mail-wake.ts`). Absent
   * until read; empty when it couldn't be read.
   */
  readonly links?: readonly string[];
};

/**
 * Opens the agent's own `mail.received` stream: `arrived` for each event,
 * `opened` each time the stream opens (the first time and after each drop).
 * Returns the stop.
 */
export type MailEvents = (listener: {
  readonly arrived: (arrival: Arrival) => void;
  readonly opened: () => void;
}) => Promise<() => void>;

/** One arrival Macro recorded, by the id of its `mail.received` event. */
export type Recorded = { readonly eventId: string; readonly arrival: Arrival };

/**
 * The arrivals Macro recorded after the one whose event id is `after` (from
 * the start of what it keeps when absent), oldest first, at most
 * {@link arrivalsPage}: exactly the mail that woke, or will wake, the agent.
 * Mail Macro screened out is never among them.
 */
export type MailArrivals = (
  after: string | undefined
) => Promise<readonly Recorded[]>;

/** The most arrivals one {@link MailArrivals} call returns. */
export const arrivalsPage = 50;

const mailEvents = ['mail.received'] as const;

const expectedFrom = (fromDomain: string | undefined): Arrival['expected'] =>
  fromDomain === undefined ? undefined : { fromDomain };

/** The agent's mail events, through the SDK, on a stream of their own. */
export const sdkMailEvents =
  ({ macro }: { readonly macro: () => Promise<Macro> }): MailEvents =>
  async ({ arrived, opened }) => {
    const connected = await macro();
    const off = connected.events.on('mail.received', (event) =>
      arrived({
        messageId: event.metadata.messageId,
        receivedAt: event.receivedAt.toISOString(),
        injectionRisk: event.injectionRisk,
        expected: expectedFrom(event.expectedFromDomain),
        traceparent: event.traceparent,
      })
    );
    // Its own stream, with its own filters: a stream's filters are fixed
    // when it opens, and chat's and calls' were opened for theirs.
    const stop = await connected.events.listen({
      filters: [{ events: [...mailEvents] }],
      onOpen: opened,
    });
    return () => {
      stop();
      off();
    };
  };

/** The agent's recorded arrivals, through the SDK. */
export const sdkMailArrivals =
  ({ macro }: { readonly macro: () => Promise<Macro> }): MailArrivals =>
  async (after) =>
    (await (await macro()).agentMailbox.arrivals({ after })).map(
      ({
        eventId,
        message,
        receivedAt,
        injectionRisk,
        expectedFromDomain,
      }) => ({
        eventId,
        arrival: {
          messageId: message.id,
          receivedAt: receivedAt.toISOString(),
          injectionRisk,
          expected: expectedFrom(expectedFromDomain),
          traceparent: undefined,
        },
      })
    );

// Only fields a listing always carries: reading one it may leave empty
// (the conversation, the time) would load each message in turn.
const headers = async (message: AgentMailMessage): Promise<Untrusted> => ({
  from: await message.from(),
  to: await message.to(),
  cc: await message.cc(),
  subject: await message.subject(),
});

const described = async (message: AgentMailMessage): Promise<Mail> => ({
  id: message.id,
  direction: await message.direction(),
  untrusted: await headers(message),
});

const sentFrom = async (result: AgentMailSendResult): Promise<SendResult> =>
  match(result)
    .with(
      { status: 'sent' },
      async ({ message }): Promise<SendResult> => ({
        status: 'sent',
        id: message.id,
        threadId: await message.threadId(),
      })
    )
    .with(
      { status: 'queued' },
      async ({ queued, sendAt }): Promise<SendResult> => ({
        status: 'queued',
        id: queued.id,
        sendAt: sendAt.toISOString(),
      })
    )
    .exhaustive();

/** The mailbox, through the SDK, as the agent's own account. */
export const sdkMailbox = ({
  macro,
  trace,
}: {
  readonly macro: () => Promise<Macro>;
  readonly trace: Trace;
}): Mailbox => ({
  info: async () => {
    const found = await (await macro()).agentMailbox.get();
    return { address: found.address, notice: found.notice ?? undefined };
  },
  list: async ({ cursor, limit }) => {
    const page = await (await macro()).agentMailbox.messages({ cursor, limit });
    return {
      messages: await Promise.all(page.messages.map(described)),
      nextCursor: page.nextCursor,
    };
  },
  read: async (messageId) => {
    // The SDK reads one message by id only through its handle, which is
    // made from the client; it still reads the agent's own mailbox only.
    const message = AgentMailMessage.byId((await macro())._client, messageId);
    return {
      id: message.id,
      direction: await message.direction(),
      threadId: await message.threadId(),
      at: await message.createdAt(),
      injectionRisk: await message.injectionRisk(),
      untrusted: {
        ...(await headers(message)),
        text: (await message.textBody()) ?? '',
      },
    };
  },
  send: ({ to, cc, subject, text, purpose }) =>
    trace('mailbox.send', async (span) => {
      span.set('mailbox.kind', 'new');
      span.set('mailbox.recipients', to.length + cc.length);
      const mailbox = (await macro()).agentMailbox;
      const sent = await mailbox.send({
        to: [...to],
        cc: [...cc],
        subject,
        textBody: text,
        idempotencyKey: mailbox.sendKey(`send: ${purpose}`),
      });
      return sentFrom(sent);
    }),
  reply: (messageId, { text, purpose }) =>
    trace('mailbox.reply', async (span) => {
      span.set('mailbox.kind', 'reply');
      const macroClient = await macro();
      const message = AgentMailMessage.byId(macroClient._client, messageId);
      return sentFrom(
        await message.reply({
          textBody: text,
          idempotencyKey: macroClient.agentMailbox.sendKey(
            `reply ${messageId}: ${purpose}`
          ),
        })
      );
    }),
  expect: (fromDomain, untilIso) =>
    trace('mailbox.expect', async (span) => {
      span.set('mailbox.from_domain', fromDomain);
      await (await macro()).agentMailbox.expect({
        fromDomain,
        until: new Date(untilIso),
      });
    }),
  cancelQueued: (queuedId) =>
    trace('mailbox.cancel_queued', async () => {
      const macroClient = await macro();
      try {
        await macroClient.agentMailbox.cancelQueued(
          AgentMailQueued.byId(macroClient._client, queuedId)
        );
        return 'cancelled';
      } catch (error) {
        if (error instanceof QueuedSendInProgressError) return 'sending';
        throw error;
      }
    }),
});
