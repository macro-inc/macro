import { z } from 'zod';

/** The longest excerpt a snapshot carries, in characters. */
export const AGENT_MAIL_EXCERPT_LIMIT = 280;

/**
 * One email in an agent teammate's mailbox as the agent posted it to a
 * conversation: a frozen copy, never the live message.
 */
export type AgentMailSnapshot = {
  subject: string;
  from: string;
  to: string[];
  /** When the email was sent, if its headers said. */
  date: Date | undefined;
  /** Plain text, at most {@link AGENT_MAIL_EXCERPT_LIMIT} characters. */
  excerpt: string;
  attachmentCount: number;
};

const agentMailSnapshotSchema = z.object({
  subject: z.string(),
  from: z.string(),
  to: z.array(z.string()),
  date: z.iso.datetime({ offset: true }).nullable(),
  excerpt: z.string(),
  attachmentCount: z.number().int().nonnegative(),
});

/**
 * Reads the email service's `GET /email/agent-mailbox/snapshots/{id}`. A body of any other shape is
 * undefined, so the card shows its neutral state instead of failing.
 */
export function parseAgentMailSnapshot(
  body: unknown
): AgentMailSnapshot | undefined {
  const parsed = agentMailSnapshotSchema.safeParse(body);
  if (!parsed.success) return undefined;
  return {
    ...parsed.data,
    date: parsed.data.date ? new Date(parsed.data.date) : undefined,
    excerpt: parsed.data.excerpt.slice(0, AGENT_MAIL_EXCERPT_LIMIT),
  };
}
