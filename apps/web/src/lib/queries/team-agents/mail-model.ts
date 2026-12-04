import type {
  TeamAgentMailboxFailure,
  TeamAgentMailboxQuery,
  TeamAgentMailboxSetupState,
  TeamAgentMailMessageQuery,
  TeamAgentMailRowFieldsFragment,
} from '@service-storage/graphql/generated/graphql';

/** A mailbox being set up (at Add) is read again this often until it has an address. */
const MAILBOX_SETUP_POLL_MS = 5_000;
/** A setup that failed is retried by the server on its own schedule; read it less often. */
const MAILBOX_FAILED_POLL_MS = 30_000;

/** One message as the mail list shows it: no body. */
export type TeamAgentMailRow = Omit<
  TeamAgentMailRowFieldsFragment,
  'at' | 'sendAt'
> & {
  at: string;
  /** When a queued send goes out. */
  sendAt: string | null;
};

/** One opened message, with its bodies. */
export type TeamAgentMail = TeamAgentMailRow & {
  cc: string[];
  textBody: string | null;
  htmlBody: string | null;
  replylessHtmlBody: string | null;
};

export type TeamAgentMailboxSetup = {
  state: TeamAgentMailboxSetupState;
  reason: TeamAgentMailboxFailure | null;
  retryAt: string | null;
};

/** The mailbox with every page of mail read so far, newest first. */
export type TeamAgentMailbox = {
  address: string | null;
  notice: string | null;
  setup: TeamAgentMailboxSetup;
  messages: TeamAgentMailRow[];
};

function dateTime(value: unknown): string | null {
  return value == null ? null : String(value);
}

function mailRow(message: TeamAgentMailRowFieldsFragment): TeamAgentMailRow {
  return {
    ...message,
    at: dateTime(message.at) ?? '',
    sendAt: dateTime(message.sendAt),
  };
}

/**
 * The mailbox of the first page with the rows of every page. A row a later
 * page repeats (mail arrived between the reads and moved it across the
 * boundary) shows once, where it was first read. Null when the viewer may
 * not read the mailbox or the agent is gone.
 */
export function teamAgentMailbox(
  pages: readonly TeamAgentMailboxQuery[]
): TeamAgentMailbox | null {
  const first = pages[0]?.user.teamAgentMailbox;
  if (!first) return null;
  const seen = new Set<string>();
  const messages: TeamAgentMailRow[] = [];
  for (const page of pages) {
    for (const message of page.user.teamAgentMailbox?.messages.messages ?? []) {
      if (seen.has(message.id)) continue;
      seen.add(message.id);
      messages.push(mailRow(message));
    }
  }
  return {
    address: first.address,
    notice: first.notice,
    setup: {
      state: first.setup.state,
      reason: first.setup.reason,
      retryAt: dateTime(first.setup.retryAt),
    },
    messages,
  };
}

/**
 * How often a mailbox without an address is read again; undefined once it
 * has one, or when there is none to read.
 */
export function mailboxSetupPollMs(
  mailbox: Pick<TeamAgentMailbox, 'address' | 'setup'> | null | undefined
): number | undefined {
  if (!mailbox || mailbox.address) return undefined;
  return mailbox.setup.state === 'FAILED'
    ? MAILBOX_FAILED_POLL_MS
    : MAILBOX_SETUP_POLL_MS;
}

/** An opened message as the pane reads it. */
export function teamAgentMail(
  message: NonNullable<
    TeamAgentMailMessageQuery['user']['teamAgentMailMessage']
  >
): TeamAgentMail {
  return { ...message, ...mailRow(message) };
}
