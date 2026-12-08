/**
 * A job as a file: `.jobs/<id>.md`. The header (YAML, machine-owned,
 * checked) is the job's state; the body is the brief the agent works from,
 * then one section per report, so a person reads the job as a page:
 *
 *     ---
 *     id: j1
 *     status: blocked
 *     …
 *     ---
 *     Sign up for Slack with my work email.
 *
 *     ## Milestone · 2026-12-01T10:05:00Z
 *
 *     Account created.
 *
 * The digest (`digest.ts`) maps onto the file and back without loss. A line
 * of the brief or of a report that looks like a report's heading gets one
 * more `\` in front, which Markdown renders away and the reader takes off.
 * Pure: the store does the IO.
 */
import { match, P } from 'ts-pattern';
import { z } from 'zod';
import {
  readFrontmatter,
  writeFrontmatter,
} from '../../context/frontmatter.ts';
import {
  Cancel,
  type Delivery,
  type Digest,
  Digest as DigestSchema,
  digestVersion,
  Priority,
  Report,
  Run,
  Status,
  Waiting,
} from './digest.ts';

/** A delivery, as the header says it. */
const FileDelivery = z.discriminatedUnion('status', [
  z.object({ status: z.literal('posted'), message_id: z.string() }),
  z.object({ status: z.literal('failed') }),
  z.object({ status: z.literal('none') }),
  z.object({ status: z.literal('coalesced') }),
  z.object({ status: z.literal('pending') }),
]);
type FileDelivery = z.infer<typeof FileDelivery>;

/** The header: every digest field but the brief and the report texts, in snake_case. */
export const JobHeader = z
  .object({
    version: z.literal(digestVersion),
    id: z.string(),
    label: z.string(),
    status: Status,
    /** Why it is due and still waiting, while it is. */
    waiting: Waiting.optional(),
    /** How soon it should run, kept in step with its Macro task's priority. Normal in a file written before the pool. */
    priority: Priority.default('normal'),
    /**
     * Whether it needs the computer: one such job runs at a time. Yes in a
     * file written before the pool, whose jobs each ran alone, with the
     * computer.
     */
    computer: z.boolean().default(true),
    /** Who asked, if a person did. */
    requested_by: z.string().optional(),
    /** The conversation it was asked in, and the thread it reports in. */
    channel: z.string().optional(),
    thread: z.string().optional(),
    /** The Macro task that tracks it, if one does. */
    macro_task_id: z.string().optional(),
    queued_at: z.string(),
    not_before: z.string().optional(),
    updated_at: z.string(),
    attempts: z.number().int().nonnegative(),
    ack: FileDelivery.optional(),
    /** The latest run. */
    run: z
      .object({
        boot_id: z.string(),
        started_at: z.string(),
        ended_at: z.string().optional(),
        outcome: Run.shape.outcome,
        quiet_notice_at: z.string().optional(),
        fallback: FileDelivery.optional(),
      })
      .optional(),
    /** What it waits on, while blocked. */
    blocker: z
      .object({
        text: z.string(),
        at: z.string(),
        message_id: z.string().optional(),
      })
      .optional(),
    /** The blocker the latest answer resumed it from. */
    answered_blocker: z
      .object({
        text: z.string(),
        at: z.string(),
        message_id: z.string().optional(),
      })
      .optional(),
    /** When its run was refused for AI credits, while paused. */
    paused_at: z.string().optional(),
    /** Called off: by whom, and when. */
    cancel: Cancel.optional(),
    answers: z
      .array(z.object({ message_id: z.string(), at: z.string() }))
      .default([]),
    /** One per report section in the body, in the same order. */
    reports: z
      .array(
        z.object({
          kind: Report.shape.kind,
          at: z.string(),
          outcome: Report.shape.outcome,
          delivery: FileDelivery,
        })
      )
      .default([]),
    cost_usd: z.number().nonnegative().optional(),
    session: z.string().optional(),
    traceparent: z.string().optional(),
  })
  .strict();
export type JobHeader = z.infer<typeof JobHeader>;

const toFileDelivery = (delivery: Delivery): FileDelivery =>
  match(delivery)
    .with({ status: 'posted' }, ({ messageId }) => ({
      status: 'posted' as const,
      message_id: messageId,
    }))
    .with(
      { status: P.union('failed', 'none', 'coalesced', 'pending') },
      ({ status }) => ({ status })
    )
    .exhaustive();

const fromFileDelivery = (delivery: FileDelivery): Delivery =>
  match(delivery)
    .with({ status: 'posted' }, ({ message_id }) => ({
      status: 'posted' as const,
      messageId: message_id,
    }))
    .with(
      { status: P.union('failed', 'none', 'coalesced', 'pending') },
      ({ status }) => ({ status })
    )
    .exhaustive();

const headings = { milestone: 'Milestone', blocker: 'Blocker', final: 'Final' };
const kindOf = Object.fromEntries(
  Object.entries(headings).map(([kind, heading]) => [heading, kind])
);
/** A report's heading, with any escapes already in front of it. */
const headingLine = /^(\\*)## (Milestone|Blocker|Final) · (\S+)(?: · (\S+))?$/;

/** A text with every line that looks like a report heading escaped once more. */
export const escaped = (text: string): string =>
  text
    .split('\n')
    .map((line) => (headingLine.test(line) ? `\\${line}` : line))
    .join('\n');

/** The text an escaped one stands for. */
export const unescaped = (text: string): string =>
  text
    .split('\n')
    .map((line) =>
      headingLine.test(line) && line.startsWith('\\') ? line.slice(1) : line
    )
    .join('\n');

const heading = (report: Report): string =>
  `## ${headings[report.kind]} · ${report.at}${
    report.outcome === undefined ? '' : ` · ${report.outcome}`
  }`;

/** The file for a digest. */
export const toFile = (digest: Digest): string => {
  const header: z.input<typeof JobHeader> = {
    version: digestVersion,
    id: digest.id,
    label: digest.label,
    status: digest.status,
    waiting: digest.waiting,
    priority: digest.priority,
    computer: digest.computer,
    requested_by: digest.asker?.userId,
    channel: digest.asker?.channelId,
    thread: digest.asker?.root,
    macro_task_id: digest.macroTaskId,
    queued_at: digest.queuedAt,
    not_before: digest.notBefore,
    updated_at: digest.updatedAt,
    attempts: digest.attempts,
    ack: digest.ack === undefined ? undefined : toFileDelivery(digest.ack),
    run:
      digest.run === undefined
        ? undefined
        : {
            boot_id: digest.run.bootId,
            started_at: digest.run.startedAt,
            ended_at: digest.run.endedAt,
            outcome: digest.run.outcome,
            quiet_notice_at: digest.run.quietNoticeAt,
            fallback:
              digest.run.fallback === undefined
                ? undefined
                : toFileDelivery(digest.run.fallback),
          },
    blocker:
      digest.blocker === undefined
        ? undefined
        : {
            text: digest.blocker.text,
            at: digest.blocker.at,
            message_id: digest.blocker.messageId,
          },
    answered_blocker:
      digest.answeredBlocker === undefined
        ? undefined
        : {
            text: digest.answeredBlocker.text,
            at: digest.answeredBlocker.at,
            message_id: digest.answeredBlocker.messageId,
          },
    paused_at: digest.pausedAt,
    cancel: digest.cancel,
    answers: digest.answers.map(({ messageId, at }) => ({
      message_id: messageId,
      at,
    })),
    reports: digest.reports.map((report) => ({
      kind: report.kind,
      at: report.at,
      outcome: report.outcome,
      delivery: toFileDelivery(report.delivery),
    })),
    cost_usd: digest.costUsd,
    session: digest.sessionPath,
    traceparent: digest.traceparent,
  };
  const body = [
    escaped(digest.request),
    ...digest.reports.map(
      (report) => `\n\n${heading(report)}\n\n${escaped(report.text)}`
    ),
  ].join('');
  return writeFrontmatter(header, JobHeader, `${body}\n`);
};

export type FromFile =
  | { readonly kind: 'ok'; readonly digest: Digest }
  | { readonly kind: 'invalid'; readonly error: string };

/** The body's parts: the brief, and each report section's heading and text. */
const sections = (
  body: string
): {
  readonly brief: string;
  readonly reports: readonly {
    readonly kind: string;
    readonly at: string;
    readonly outcome: string | undefined;
    readonly text: string;
  }[];
} => {
  const lines = body.replace(/\n$/, '').split('\n');
  const starts = lines.flatMap((line, index) => {
    const found = headingLine.exec(line);
    return found === null || found[1] !== '' ? [] : [index];
  });
  // The brief runs up to the blank line before the first heading; a
  // section's text from the blank line after its heading to the blank line
  // before the next (or the end).
  const chunk = (from: number, to: number, afterHeading: boolean): string => {
    let part = lines.slice(from, to);
    if (afterHeading && part[0] === '') part = part.slice(1);
    if (to < lines.length && part.at(-1) === '') part = part.slice(0, -1);
    return unescaped(part.join('\n'));
  };
  return {
    brief: chunk(0, starts[0] ?? lines.length, false),
    reports: starts.map((start, index) => {
      const found = headingLine.exec(lines[start] ?? '');
      return {
        kind: kindOf[found?.[2] ?? ''] ?? '',
        at: found?.[3] ?? '',
        outcome: found?.[4],
        text: chunk(start + 1, starts[index + 1] ?? lines.length, true),
      };
    }),
  };
};

/** The digest a file holds, or why it holds none. `id` is the file's name. */
export const fromFile = (text: string, id: string): FromFile => {
  const read = readFrontmatter(text, JobHeader);
  if (read.kind === 'none')
    return { kind: 'invalid', error: 'it has no header' };
  if (read.kind === 'invalid') return read;
  const header = read.data;
  if (header.id !== id)
    return {
      kind: 'invalid',
      error: `its header names job ${header.id}, not ${id}`,
    };
  const body = sections(read.body);
  if (body.reports.length !== header.reports.length)
    return {
      kind: 'invalid',
      error: `its body has ${body.reports.length} report sections, its header ${header.reports.length}`,
    };
  const mismatch = header.reports.findIndex((report, index) => {
    const section = body.reports[index];
    return (
      section === undefined ||
      section.kind !== report.kind ||
      section.at !== report.at ||
      section.outcome !== report.outcome
    );
  });
  if (mismatch !== -1)
    return {
      kind: 'invalid',
      error: `report ${mismatch + 1}'s section doesn't match its header`,
    };
  const asker =
    header.channel === undefined
      ? undefined
      : {
          channelId: header.channel,
          ...(header.thread === undefined ? {} : { root: header.thread }),
          ...(header.requested_by === undefined
            ? {}
            : { userId: header.requested_by }),
        };
  const digest = DigestSchema.safeParse({
    version: header.version,
    id: header.id,
    label: header.label,
    request: body.brief,
    asker,
    macroTaskId: header.macro_task_id,
    priority: header.priority,
    computer: header.computer,
    status: header.status,
    waiting: header.waiting,
    queuedAt: header.queued_at,
    notBefore: header.not_before,
    updatedAt: header.updated_at,
    attempts: header.attempts,
    ack: header.ack === undefined ? undefined : fromFileDelivery(header.ack),
    run:
      header.run === undefined
        ? undefined
        : {
            bootId: header.run.boot_id,
            startedAt: header.run.started_at,
            endedAt: header.run.ended_at,
            outcome: header.run.outcome,
            quietNoticeAt: header.run.quiet_notice_at,
            fallback:
              header.run.fallback === undefined
                ? undefined
                : fromFileDelivery(header.run.fallback),
          },
    blocker:
      header.blocker === undefined
        ? undefined
        : {
            text: header.blocker.text,
            at: header.blocker.at,
            messageId: header.blocker.message_id,
          },
    answeredBlocker:
      header.answered_blocker === undefined
        ? undefined
        : {
            text: header.answered_blocker.text,
            at: header.answered_blocker.at,
            messageId: header.answered_blocker.message_id,
          },
    pausedAt: header.paused_at,
    cancel: header.cancel,
    answers: header.answers.map(({ message_id, at }) => ({
      messageId: message_id,
      at,
    })),
    reports: header.reports.map((report, index) => ({
      kind: report.kind,
      text: body.reports[index]?.text ?? '',
      outcome: report.outcome,
      at: report.at,
      delivery: fromFileDelivery(report.delivery),
    })),
    costUsd: header.cost_usd,
    sessionPath: header.session,
    traceparent: header.traceparent,
  });
  return digest.success
    ? { kind: 'ok', digest: withoutUndefined(digest.data) }
    : {
        kind: 'invalid',
        error: digest.error.issues
          .map(({ path, message }) => `${path.join('.')}: ${message}`)
          .join('; '),
      };
};

/** A digest without keys set to undefined, as one built by the transitions is. */
const withoutUndefined = (digest: Digest): Digest =>
  DigestSchema.parse(JSON.parse(JSON.stringify(digest)));
