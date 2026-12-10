// Threads of several messages, and the thread view's parts.

import type { Locator, Page } from '@playwright/test';
import { expect, type Mailbox, type ThreadPreview } from './fixtures';
import { send } from './http';
import type { Mail } from './stack';

/** A message of a thread as the email service answers it. */
export type ThreadMessage = {
  db_id: string;
  is_draft: boolean;
  is_read: boolean;
  replying_to_id: string | null;
  body_text: string | null;
  [field: string]: unknown;
};

/**
 * Delivers `bodies.length` messages as one conversation, each a reply to the
 * one before, and waits until Macro holds them all. The thread is named after
 * its latest message: `Re: <subject>` once there is a reply. With
 * `aSecondApart` each message arrives in a later second than the one before:
 * a thread orders its messages by their date, which Outlook keeps to the
 * second.
 */
export async function deliverThread(
  mailbox: Mailbox,
  subject: string,
  bodies: (Pick<Mail, 'text' | 'html'> & Partial<Pick<Mail, 'from'>>)[],
  options: { aSecondApart?: boolean } = {}
): Promise<ThreadPreview> {
  const key = subject.toLowerCase().replace(/[^a-z0-9]+/g, '-');
  for (const [index, body] of bodies.entries()) {
    if (options.aSecondApart && index > 0) {
      const before = Math.floor(Date.now() / 1000);
      await expect
        .poll(() => Math.floor(Date.now() / 1000), { intervals: [100] })
        .toBeGreaterThan(before);
    }
    await mailbox.deliver({
      from: 'Grace <grace@example.com>',
      ...body,
      subject: index === 0 ? subject : `Re: ${subject}`,
      messageId: `${key}-${index + 1}@example.com`,
      inReplyTo: index === 0 ? undefined : `${key}-${index}@example.com`,
    });
  }
  const thread = await mailbox.synced(
    bodies.length > 1 ? `Re: ${subject}` : subject
  );
  await expect
    .poll(async () => (await threadMessages(mailbox, thread.id)).length)
    .toBe(bodies.length);
  return thread;
}

/** The thread's messages, drafts included, oldest first. */
export async function threadMessages(
  mailbox: Mailbox,
  threadId: string
): Promise<ThreadMessage[]> {
  const response = await mailbox.api(
    `/email/email/threads/${threadId}?limit=100`
  );
  // An answer that is not the thread must not read as a thread without
  // messages.
  if (!response.ok)
    throw new Error(`no thread ${threadId}: ${response.status}`);
  const body = (await response.json()) as {
    thread?: { messages?: ThreadMessage[] };
  };
  return [...(body.thread?.messages ?? [])].reverse();
}

/** The card of the message whose text contains `text`. */
export function messageCard(page: Page, text: string): Locator {
  return page.locator('[data-message-body-id]').filter({ hasText: text });
}

/** The date in a message's header, such as "Dec 10", for mail of this year. */
export function messageDate(card: Locator): Locator {
  return card.getByText(/^[A-Z][a-z]{2} \d{1,2}$/);
}

/**
 * Watches the first element matching `selector` on every frame the page
 * paints, until `stop`, which answers what the frames showed, one entry per
 * change. Each element is numbered when it first shows, and 0 is none, so
 * [1, 0] is a box that closed once, [1, 0, 1, 0] one that came back, and
 * [1, 0, 2, 0] one that came back as a new box.
 */
export async function watchElement(
  page: Page,
  selector: string
): Promise<{ stop(): Promise<number[]> }> {
  const watch = await page.evaluateHandle((selector) => {
    const numbers = new WeakMap<Element, number>();
    let shown = 0;
    const changes: number[] = [];
    let watching = true;
    const frame = () => {
      if (!watching) return;
      const element = document.querySelector(selector);
      let number = 0;
      if (element) {
        if (!numbers.has(element)) numbers.set(element, ++shown);
        number = numbers.get(element) ?? 0;
      }
      if (changes.at(-1) !== number) changes.push(number);
      requestAnimationFrame(frame);
    };
    frame();
    return {
      stop: () => {
        watching = false;
        return changes;
      },
    };
  }, selector);
  return { stop: () => watch.evaluate((watching) => watching.stop()) };
}

/**
 * The bytes the email service answers for a received attachment of a thread,
 * by file name; undefined while the service does not answer them.
 */
export async function storedAttachment(
  mailbox: Mailbox,
  threadId: string,
  filename: string
): Promise<Buffer | undefined> {
  const thread = await mailbox.api(
    `/email/email/threads/${threadId}?limit=100`
  );
  if (!thread.ok) return undefined;
  const { thread: held } = (await thread.json()) as {
    thread?: {
      messages?: { attachments?: { db_id: string; filename: string }[] }[];
    };
  };
  const stored = (held?.messages ?? [])
    .flatMap((message) => message.attachments ?? [])
    .find((attachment) => attachment.filename === filename);
  if (!stored) return undefined;
  const answer = await mailbox.api(`/email/email/attachments/${stored.db_id}`);
  if (!answer.ok) return undefined;
  const { attachment } = (await answer.json()) as {
    attachment: { data_url?: string };
  };
  if (!attachment.data_url) return undefined;
  // The local stack's storage is behind its proxy, signed by the development
  // authority that `send` trusts.
  const file = await send(attachment.data_url);
  if (file.status !== 200) return undefined;
  return file.body;
}
