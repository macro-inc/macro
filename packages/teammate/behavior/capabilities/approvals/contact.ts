/**
 * Writing first to someone outside the team: a danger (`contact_outsider`)
 * like a payment, since it speaks for the team to someone who never asked to
 * hear from it. A first email (sendMyEmail) or chat message (a DM, or a post
 * in a channel) to a person who is not on the team and has not written to
 * the agent there first needs a person's yes; replies, and writing to
 * itself, to teammates or to people who wrote first, never do. Pure but for
 * its ports.
 */
import { DangerousAction } from '../browser/danger.ts';

/** Who is on the agent's team, by Macro id; the owner is one of them. */
export type Team = { readonly ids: ReadonlySet<string> };

/** What the check reads, and the approval it spends. */
export type ContactPorts = {
  readonly team: () => Promise<Team>;
  /** The agent's own addresses, lower case: its mailbox's and its account's. */
  readonly mine: () => Promise<ReadonlySet<string>>;
  /**
   * The addresses, lower case, that mail in the agent's own mailbox came
   * from, as far back as it reads. One missing only makes the agent ask.
   */
  readonly mailedMe: () => Promise<ReadonlySet<string>>;
  /** The channel's members other than the agent, by Macro id. */
  readonly others: (channelId: string) => Promise<readonly string[]>;
  /**
   * Who posted in the channel, by Macro id, as far back as it reads. One
   * missing only makes the agent ask.
   */
  readonly posted: (channelId: string) => Promise<ReadonlySet<string>>;
  /** Spends a request people approved on this danger: false when it can't be. */
  readonly useApproval: (
    approval: string,
    danger: 'contact_outsider'
  ) => Promise<boolean>;
};

export type ContactContext = { readonly contact: ContactPorts };

/** A Macro id's address: `macro|ada@example.com` is `ada@example.com`. */
export const addressOf = (id: string): string | undefined =>
  id.startsWith('macro|') ? id.slice('macro|'.length).toLowerCase() : undefined;

/** The address in `Ada <ada@example.com>`, or the whole value, lower case. */
export const bareAddress = (value: string): string =>
  (/<([^<>]+)>/.exec(value)?.[1] ?? value).trim().toLowerCase();

/**
 * The recipients of a new email who are not the agent, never mailed it, and
 * are outside the team. Each is read only when still needed, cheapest
 * first: mail to people who wrote reads nothing more, and mail to the agent
 * itself never reads the team.
 */
export const emailOutsiders = async (
  ports: ContactPorts,
  recipients: readonly string[]
): Promise<readonly string[]> => {
  const mailed = await ports.mailedMe();
  const unmailed = recipients.filter(
    (recipient) => !mailed.has(bareAddress(recipient))
  );
  if (unmailed.length === 0) return [];
  const mine = await ports.mine();
  const others = unmailed.filter(
    (recipient) => !mine.has(bareAddress(recipient))
  );
  if (others.length === 0) return [];
  const team = new Set(
    [...(await ports.team()).ids].flatMap((id) => addressOf(id) ?? [])
  );
  return others.filter((recipient) => !team.has(bareAddress(recipient)));
};

/** The channel's members who are outside the team and never posted in it. */
export const chatOutsiders = async (
  ports: ContactPorts,
  channelId: string
): Promise<readonly string[]> => {
  const team = (await ports.team()).ids;
  const outside = (await ports.others(channelId)).filter((id) => !team.has(id));
  if (outside.length === 0) return [];
  const posted = await ports.posted(channelId);
  return outside.filter((id) => !posted.has(id));
};

/**
 * Lets a first message to `outsiders` go only with a request people
 * approved for this danger, used up here; throws `DangerousAction`
 * otherwise, naming the one `action` (the email, the DM) so asking about it
 * twice finds one request. Nothing to check when there are none.
 */
export const clearContact = async (
  ports: ContactPorts,
  outsiders: readonly string[],
  approval: string | undefined,
  action: string
): Promise<void> => {
  if (outsiders.length === 0) return;
  if (approval === undefined)
    throw new DangerousAction('contact_outsider', 'unapproved', action);
  if (!(await ports.useApproval(approval, 'contact_outsider')))
    throw new DangerousAction('contact_outsider', 'approval_unusable', action);
};
