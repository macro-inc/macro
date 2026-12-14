import type {
  ApiContactInfo,
  ApiDraftContactInfo,
  ApiThreadPreviewCursorInner,
  CalendarInvitation,
  GetThreadResponses,
  MailboxOperation,
  ReadReceiptCursor,
  UpdateThreadStateRequest,
} from '../../../generated/email/types.gen';
import type { EmailFollowupCommand } from '../../../generated/storage/types.gen';
import { documentCard, type MentionPart, wrapXml } from '../../mentions';
import { type IterationOptions, iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Calendar } from '../calendar/calendar';
import { CalendarEvent } from '../calendar/event';
import type { Channel } from '../channels/channel';
import { shareWithChannel } from '../channels/share';
import { PropertiedEntity } from '../entity';
import { Project } from '../projects/project';
import { entitySearch } from '../search/options';
import { EntityAccess } from '../sharing/access';
import {
  type SharePermissionOptions,
  sharePermissionBody,
} from '../sharing/permissions';
import { EmailAttachment } from './attachment';
import { EmailDraft } from './draft';
import type { Label } from './label';
import { Link } from './link';
import { EmailMessage } from './message';
import {
  type EmailReadReceiptEvent,
  emailReadReceiptEvent,
} from './read-receipts';

type ThreadDetail = GetThreadResponses[200]['thread'];

/** Options for replying within an email thread. */
export interface ReplyEmailOptions {
  /** Recipients. */
  to: ApiDraftContactInfo[];
  /** Cc recipients. */
  cc?: ApiDraftContactInfo[];
  /** Bcc recipients. */
  bcc?: ApiDraftContactInfo[];
  /** Plain-text body. */
  bodyText: string;
  /** Subject line. Defaults to the subject of the thread's first message. */
  subject?: string;
  /** The message being replied to. */
  replyingTo?: EmailMessage;
}

/** Open tracking for a sent message the caller can access through a relationship. */
export interface EmailReadReceipt {
  /** The tracked message. */
  message: EmailMessage;

  /** Recorded opens, including automatic image loads; rapid repeats count once. */
  openCount: number;

  /** Earlier aggregate opens that have no detailed history. */
  historicalOpenCount: number;

  /** When the first counted open happened, if any. */
  firstOpenedAt?: string;

  /** When the latest counted open happened, if any. */
  lastOpenedAt?: string;
}

/**
 * An email thread. A free-to-construct handle: the detail record (including
 * up to the first 100 messages) loads lazily on first field access.
 */
export class EmailThread extends PropertiedEntity<ThreadDetail> {
  /** Access requests and direct user grants. */
  readonly access = new EntityAccess(this.client, 'email_thread', this);

  /**
   * Read follow-up state for this thread.
   *
   * @readonly
   */
  async followup() {
    return unwrap(
      await this.client.storage.getEmailFollowup({
        path: { thread_id: this.id },
      }),
    );
  }

  /**
   * Set or remove a follow-up using a persisted operation id and revision.
   *
   * @write
   * @idempotent
   */
  async setFollowup(command: EmailFollowupCommand) {
    return unwrap(
      await this.client.storage.setEmailFollowup({
        path: { thread_id: this.id },
        body: command,
      }),
    );
  }

  /**
   * Read this thread's calendar invitations.
   *
   * @readonly
   */
  async calendarInvitations() {
    return unwrap(
      await this.client.email.getThreadCalendarInvitations({
        path: { thread_id: this.id },
      }),
    );
  }

  /** Copy a shared event from this thread to the requester's calendar.
   * A published `.ics`, such as one sent with Forward by email, returns a
   * handle to the synced snapshot. The event is read from the saved message, never from the
   * caller, and lands the way {@link CalendarEvent.addToCalendar} adds a
   * channel-shared one: the meeting's iCalendar UID and organizer, only the
   * requester as a guest, no join link, nobody notified. Refused with
   * `invalid_input` for an invitation, which is answered from the calendar
   * instead, `already_on_calendar` when the meeting is already on one of
   * their calendars, whichever calendar is named (it cannot be added to
   * another of theirs either), and `copy_refused` when Google will not
   * import it.
   *
   * @write
   * @openworld
   */
  async addEventToCalendar(
    message: EmailMessage,
    invitation: CalendarInvitation,
    options: { calendar?: Calendar } = {},
  ): Promise<CalendarEvent> {
    const record = unwrap(
      await this.client.email.copyThreadCalendarInvitation({
        path: {
          thread_id: this.id,
          message_id: message.id,
          invitation_id: invitation.id,
        },
        body: { calendarId: options.calendar?.id },
      }),
    );
    return CalendarEvent.fromRecord(this.client, record);
  }

  /**
   * Open totals; public links excluded.
   * Requires ownership, direct sharing or team access. Newest message first.
   * Automatic image loads do not prove a person read the mail.
   *
   * @readonly
   */
  async readReceipts(): Promise<EmailReadReceipt[]> {
    const { receipts } = unwrap(
      await this.client.email.getThreadReadReceipts({
        path: { thread_id: this.id },
      }),
    );
    return receipts.map((receipt) => ({
      message: EmailMessage.byId(this.client, receipt.message_id),
      openCount: receipt.open_count,
      historicalOpenCount: receipt.historical_open_count,
      firstOpenedAt: receipt.first_opened_at ?? undefined,
      lastOpenedAt: receipt.last_opened_at ?? undefined,
    }));
  }

  /**
   * A sent message's open history.
   * Newest first, auto-paginated; `maxItems` caps the total.
   * Ownership, direct sharing or team access is checked on every page;
   * public links do not grant access. Older totals may have no detailed history.
   *
   * @readonly
   */
  readReceiptEvents(
    message: EmailMessage,
    options?: IterationOptions,
  ): AsyncGenerator<EmailReadReceiptEvent> {
    return iterate('EmailThread.readReceiptEvents', options, {}, () =>
      paginate<EmailReadReceiptEvent, ReadReceiptCursor>(async (cursor) => {
        const page = unwrap(
          await this.client.email.getMessageReadReceiptEvents({
            path: { thread_id: this.id, message_id: message.id },
            query: {
              before_at: cursor?.observed_at,
              before_id: cursor?.id,
            },
          }),
        );
        return {
          items: page.events.map((event) =>
            emailReadReceiptEvent(this.client, event),
          ),
          nextCursor: page.next_cursor,
        };
      }),
    );
  }

  /**
   * Change project membership or share permissions for this thread.
   *
   * @write
   * @idempotent
   */
  async update(options: {
    project?: Project | null;
    sharePermission?: SharePermissionOptions;
  }): Promise<void> {
    await this.mutate((c) =>
      c.storage.editThreadV2({
        path: { thread_id: this.id },
        body: {
          projectId:
            options.project === undefined
              ? undefined
              : (options.project?.id ?? null),
          sharePermission: options.sharePermission
            ? sharePermissionBody(options.sharePermission)
            : undefined,
        },
      }),
    );
  }

  /** Favorites identify email threads as `email_thread`. */
  readonly entityType = 'email_thread';

  /**
   * Share this email thread with a channel's current members, as posting it in the
   * channel does. The caller must be in the channel and able to share the
   * email thread; sharing again changes nothing.
   *
   * @write
   * @idempotent
   */
  async shareWithChannel(channel: Channel): Promise<void> {
    await shareWithChannel(this.client, channel, 'thread', this.id);
  }

  /** The properties service identifies email threads as `THREAD`. */
  protected readonly propertyEntityType = 'THREAD';

  protected async fetch(): Promise<ThreadDetail> {
    const { thread } = unwrap(
      await this.client.email.getThread({
        path: { thread_id: this.id },
        query: { limit: 100 },
      }),
    );
    return thread;
  }

  /**
   * The thread's URL in the Macro web app; hand it to users as the link.
   *
   * @readonly
   */
  webUrl(): string {
    return `${this.client.webAppUrl}/app/mail/${this.id}`;
  }

  /** Identity, loaded detail and {@link webUrl}, so serialized handles carry their link. */
  override toJSON() {
    return { ...super.toJSON(), url: this.webUrl() };
  }

  /** A handle to a thread by id. Details load on first access. */
  static byId(client: MacroClient, id: string): EmailThread {
    return new EmailThread(client, id);
  }

  /**
   * A handle seeded from an inbox preview with the thread columns it carries.
   * Its subject is the latest message's and its times are inbox sort times,
   * so `subject()` and the timestamps still read the thread.
   */
  static fromPreview(
    client: MacroClient,
    preview: ApiThreadPreviewCursorInner,
  ): EmailThread {
    return new EmailThread(client, preview.id).withListed({
      is_read: preview.isRead,
      inbox_visible: preview.inboxVisible,
      link_id: preview.linkId,
      provider_id: preview.providerId,
    });
  }

  /** When the thread was created. */
  readonly createdAt = this.field('created_at');

  /** When the thread was last updated. */
  readonly updatedAt = this.field('updated_at');

  /** Whether the thread has been read. */
  readonly isRead = this.field('is_read');

  /** Whether the thread is visible in the inbox (i.e. not archived). */
  readonly inboxVisible = this.field('inbox_visible');

  /** The viewer's access level to this thread. */
  readonly accessLevel = this.field('access_level');

  /** The provider-internal thread id (e.g. Gmail/Outlook), if any. */
  readonly providerId = this.field('provider_id');

  /** The inbox (email link) that owns this thread. */
  readonly link = this.mappedField('link_id', (id) =>
    Link.byId(this.client, id),
  );

  /** The project this thread is attached to, if any. */
  readonly project = this.mappedField('project_id', (id) =>
    id ? Project.byId(this.client, id) : undefined,
  );

  /** Timestamp of the latest inbound message, if any. */
  readonly latestInboundAt = this.field('latest_inbound_message_ts');

  /** Timestamp of the latest outbound message, if any. */
  readonly latestOutboundAt = this.field('latest_outbound_message_ts');

  /** Timestamp of the latest non-spam message, if any. */
  readonly latestNonSpamAt = this.field('latest_non_spam_message_ts');

  /**
   * The thread's subject, from its first message with one.
   *
   * @readonly
   */
  async subject(): Promise<string | undefined> {
    const { messages } = await this.detail.get();
    for (const m of messages) if (m.subject) return m.subject;
    return undefined;
  }

  /**
   * Everyone on the thread (senders and recipients), deduped by email.
   * Derived from the thread's first 100 messages.
   *
   * @readonly
   */
  async participants(): Promise<ApiContactInfo[]> {
    const { messages } = await this.detail.get();
    const seen = new Map<string, ApiContactInfo>();
    for (const m of messages) {
      for (const c of [m.from, ...m.to, ...m.cc, ...m.bcc]) {
        if (c && !seen.has(c.email)) seen.set(c.email, c);
      }
    }
    return [...seen.values()];
  }

  /**
   * The thread's messages, newest first. Returns the newest 5 unless `limit`
   * (at most 100) says otherwise.
   *
   * @readonly
   */
  async messages(opts?: {
    since?: string;
    limit?: number;
  }): Promise<EmailMessage[]> {
    const records = unwrap(
      await this.client.email.getThreadMessagesHandler({
        path: { id: this.id },
        query: {
          ...(opts?.since ? { since: opts.since } : {}),
          ...(opts?.limit ? { limit: opts.limit } : {}),
        },
      }),
    );
    return records.map((r) => EmailMessage.from(this.client, r));
  }

  /**
   * The unsent drafts among this thread's first 100 messages, from the thread detail.
   *
   * @readonly
   */
  async drafts(): Promise<EmailDraft[]> {
    const { messages } = await this.detail.get();
    return messages
      .filter((m) => m.is_draft && !m.is_sent)
      .map((m) => EmailDraft.byId(this.client, m.db_id));
  }

  /**
   * The attachments across this thread's first 100 messages, pre-seeded from the thread detail.
   *
   * @readonly
   */
  async attachments(): Promise<EmailAttachment[]> {
    const { messages } = await this.detail.get();
    return messages.flatMap((m) =>
      m.attachments.map((a) => EmailAttachment.from(this.client, a)),
    );
  }

  /**
   * Send a plain-text reply in this thread; an agent's program is refused
   * (403) and replies through a review or `email.sendConfirmed` with
   * `replyingTo` instead. Returns a handle when the API reports the created
   * message's id.
   *
   * @send
   * @openworld
   */
  async reply(opts: ReplyEmailOptions): Promise<EmailMessage | undefined> {
    const subject = opts.subject ?? (await this.subject()) ?? '';
    const { message } = await this.mutate((c) =>
      c.email.sendMessage({
        body: {
          message: {
            thread_db_id: this.id,
            replying_to_id: opts.replyingTo?.id ?? null,
            to: opts.to,
            cc: opts.cc ?? null,
            bcc: opts.bcc ?? null,
            subject,
            body_text: opts.bodyText,
          },
        },
      }),
    );
    return message.db_id
      ? EmailMessage.byId(this.client, message.db_id)
      : undefined;
  }

  /**
   * Archive the thread (or unarchive with `false`).
   *
   * @write
   * @openworld
   * @idempotent
   */
  async archive(archived = true): Promise<void> {
    await this.mutate((c) =>
      c.email.archiveThread({
        path: { id: this.id },
        body: { value: archived },
      }),
    );
  }

  /**
   * Archive many threads (or unarchive with `false`), sending one request per
   * 100 threads. Resolves to the threads whose state could not change.
   */
  static async archiveMany(
    client: MacroClient,
    threads: EmailThread[],
    archived = true,
  ): Promise<EmailThread[]> {
    const unchanged: EmailThread[] = [];
    for (let start = 0; start < threads.length; start += 100) {
      const batch = threads.slice(start, start + 100);
      const result = unwrap(
        await client.email.archiveThreads({
          body: {
            thread_ids: batch.map((thread) => thread.id),
            value: archived,
          },
        }),
      );
      const failed = new Set(result.failed_thread_ids);
      for (const thread of batch) {
        thread.detail.clear();
        if (failed.has(thread.id)) unchanged.push(thread);
      }
    }
    return unchanged;
  }

  /**
   * Update provider-neutral read, trash, spam, or star state.
   *
   * @destructive
   * @openworld
   * @idempotent
   */
  async updateState(request: UpdateThreadStateRequest): Promise<void> {
    await this.mutate((c) =>
      c.email.updateThreadState({ path: { id: this.id }, body: request }),
    );
  }

  /**
   * Read pending or failed mailbox changes without initiating a retry.
   *
   * @readonly
   */
  async operations(): Promise<MailboxOperation[]> {
    return unwrap(
      await this.client.email.threadOperations({ path: { id: this.id } }),
    );
  }

  /**
   * Mark the thread as seen.
   *
   * @write
   * @idempotent
   */
  async markSeen(): Promise<void> {
    await this.mutate((c) => c.email.threadSeen({ path: { id: this.id } }));
  }

  /**
   * Add a label to every message in the thread.
   *
   * @write
   * @openworld
   * @idempotent
   */
  async addLabel(label: Label): Promise<void> {
    await this.mutate((c) =>
      c.email.addRemoveThreadLabel({
        path: { id: this.id },
        body: { label_id: label.id, value: true },
      }),
    );
  }

  /**
   * Remove a label from every message in the thread.
   *
   * @write
   * @openworld
   * @idempotent
   */
  async removeLabel(label: Label): Promise<void> {
    await this.mutate((c) =>
      c.email.addRemoveThreadLabel({
        path: { id: this.id },
        body: { label_id: label.id, value: false },
      }),
    );
  }

  /**
   * Attach the thread to a project, or clear the project with `null`.
   *
   * @write
   * @idempotent
   */
  async moveToProject(project: Project | null): Promise<void> {
    await this.mutate((c) =>
      c.email.updateThreadProject({
        path: { thread_id: this.id },
        body: { projectId: project?.id ?? null },
      }),
    );
  }

  /** Search email threads by subject and content, most relevant first, auto-paginated; `maxItems` caps the total. */
  static search = entitySearch({
    filters: { email_filters: {} },
    type: 'email',
    make: (client, hit) => new EmailThread(client, hit.thread_id),
  });

  /**
   * A chip for it. It carries no mention: posting an email thread never
   * shares it with a channel.
   *
   * @readonly
   */
  toMention(): MentionPart {
    return {
      tag: wrapXml('m-document-mention', {
        documentId: this.id,
        documentName: '',
        blockName: 'email',
        blockParams: {},
      }),
    };
  }

  /**
   * A card for it. It shows the subject, people and latest message, live for
   * each viewer with their own access, and never shares the thread with a
   * channel.
   *
   * @readonly
   */
  toCard(): MentionPart {
    return documentCard({
      documentId: this.id,
      documentName: '',
      blockName: 'email',
    });
  }
}
