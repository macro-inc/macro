import type { CreatePrivateLink } from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { AgentSession } from '../agent-sessions/agent-session';
import type { CallRecord } from '../calls/call-record';
import type { Channel } from '../channels/channel';
import { Message } from '../channels/message';
import type { Chat } from '../chats/chat';
import type { Database } from '../databases/database';
import type { Document } from '../documents/document';
import type { EmailThread } from '../email/thread';
import type { Initiative } from '../initiatives/initiative';
import type { Project } from '../projects/project';

/**
 * An item a private link can point at: a document (task, spreadsheet), a
 * channel or one of its messages, a chat, a project or folder, an agent
 * session, an email thread, a database or a call.
 */
export type PrivateLinkItem =
  | Document
  | Channel
  | Message
  | Chat
  | Project
  | Initiative
  | AgentSession
  | EmailThread
  | Database
  | CallRecord;

/** The item whose access decides who may open a link to `item`. */
function subjectOf(
  item: PrivateLinkItem,
): Pick<CreatePrivateLink, 'entityType' | 'entityId'> {
  if (item instanceof Message) {
    return { entityType: 'channel', entityId: item.channelId };
  }
  if (item instanceof AgentSession) {
    return { entityType: 'agent_session', entityId: item.id };
  }
  return { entityType: item.entityType, entityId: item.id };
}

/**
 * Links to Macro items for use outside Macro that open only for people who
 * can already see the item in Macro.
 *
 * @routing Use when a link to a Macro item goes outside Macro (a GitHub pull request or issue, an email, Slack); not for links in Macro messages, documents or your reply to the user (use webUrl()).
 *
 * @agent
 * ## Private links
 *
 * - `macro.privateLinks.create(item)` returns `<app>/app/l/<token>` for any item handle with a page. It opens only for someone signed in to Macro who can already see the item through Macro's sharing (owner, share, team, channel, project), never through a public link, and shows nobody else the item's name, kind or anything else.
 * - Use it whenever you write a Macro link somewhere outside Macro, such as a pull request description or comment, instead of `webUrl()`, which opens for anyone when the item has a public link.
 * - A message's link opens the message in its channel, for the channel's members.
 * - The same item always gets the same link, so creating it again is harmless.
 *
 * ```typescript
 * // "Mention the spec in the PR description."
 * export async function main({macro}: CodeContext) {
 *   let spec;
 *   for await (const found of macro.documents.search('payments spec')) {
 *     spec = found;
 *     break;
 *   }
 *   if (!spec) return {data: {found: false}};
 *   return {data: {link: await macro.privateLinks.create(spec)}};
 * }
 * ```
 */
export class PrivateLinksNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * A link to the item for outside Macro (GitHub, email, Slack) that only
   * people who can already see it in Macro can open, never through a public
   * link, and that names nothing about it to anyone else. Prefer it to
   * `webUrl()` for any link that leaves Macro. The same item always gets the
   * same link.
   *
   * @write
   * @idempotent
   */
  async create(item: PrivateLinkItem): Promise<string> {
    // The service stores the item's page relative to `/app`, as the web app
    // routes it.
    const page = new URL(item.webUrl());
    const path = `${page.pathname.replace(/^\/app(?=\/)/, '')}${page.search}`;

    const { token } = unwrap(
      await this.client.storage.createPrivateLink({
        body: { ...subjectOf(item), path },
      }),
    );
    return `${this.client.webAppUrl}/app/l/${token}`;
  }
}
