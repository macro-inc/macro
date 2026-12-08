import type {
  Mailbox,
  MailWithBody,
  Sent,
} from '../behavior/capabilities/mailbox/macro.ts';

export type FakeMailbox = Mailbox & {
  /** Mail the agent sent, in order. Nothing is delivered. */
  readonly sent: {
    readonly to: readonly string[];
    readonly subject: string;
    readonly text: string;
  }[];
  /** Messages in the inbox, by id; add to them to set a scene. */
  readonly inbox: Map<string, MailWithBody>;
  /** Mail the agent said it expects, in order. */
  readonly expected: { readonly fromDomain: string; readonly until: string }[];
};

/** The agent's mailbox, in memory: an inbox a test fills, and sends that are recorded, never delivered. */
export const fakeMailbox = (address = 'agent@example.com'): FakeMailbox => {
  const sent: FakeMailbox['sent'] = [];
  const expected: FakeMailbox['expected'] = [];
  const inbox = new Map<string, MailWithBody>();
  let next = 0;
  const made = (): Sent => {
    next += 1;
    return { status: 'sent', id: `sent-${next}` };
  };
  return {
    sent,
    inbox,
    expected,
    info: async () => ({ address, notice: undefined }),
    list: async () => ({
      messages: [...inbox.values()].map(({ id, direction, untrusted }) => ({
        id,
        direction,
        untrusted: {
          from: untrusted.from,
          to: untrusted.to,
          cc: untrusted.cc,
          subject: untrusted.subject,
        },
      })),
      nextCursor: undefined,
    }),
    read: async (messageId) => {
      const found = inbox.get(messageId);
      if (found === undefined) throw new Error(`no message ${messageId}`);
      return found;
    },
    send: async ({ to, subject, text }) => {
      sent.push({ to, subject, text });
      return made();
    },
    reply: async (messageId, { text }) => {
      const found = inbox.get(messageId);
      if (found === undefined) throw new Error(`no message ${messageId}`);
      sent.push({
        to: [found.untrusted.from],
        subject: `Re: ${found.untrusted.subject}`,
        text,
      });
      return made();
    },
    expect: async (fromDomain, until) => {
      expected.push({ fromDomain, until });
    },
    // Nothing is ever queued: every send is sent at once.
    cancelQueued: async (queuedId) => {
      throw new Error(`no queued send ${queuedId}`);
    },
  };
};
