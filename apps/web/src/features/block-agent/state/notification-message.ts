/**
 * Telling an event notification apart from a prompt.
 *
 * A Cursor run that subscribes to something outside the conversation — a CI
 * run, a thread, a timer — gets told about it by a prompt Cursor writes
 * itself, wrapped in `<system_notification …>` (see `CursorSystemNotificationNode`
 * in lexical-core). The fold records it as a user message like any other, so
 * by author it is indistinguishable from something a person typed. It is
 * not: nobody sent it, so it should not sit in a prompt bubble under
 * someone's name.
 *
 * Cursor also starts a run of its own when background work the agent began
 * finishes, such as a subagent. That prompt wraps a `<system_notification>`
 * with no `source` around one `<task>` report per finished task, and
 * may come between a `<timestamp>` and a `<user_query>` telling the agent
 * what to do next:
 *
 * ```text
 * <timestamp>Monday, Dec 7, 2026, 8:41 AM (UTC)</timestamp>
 * <system_notification>
 * The following task has finished. …
 *
 * <task>
 * kind: subagent
 * status: success
 * title: Audit the change
 * detail: This is the last output of the subagent: …
 * </task>
 * </system_notification>
 * <user_query>Perform any necessary follow-up actions …</user_query>
 * ```
 *
 * Each report reads as the same one-line row as a Claude Code task report.
 */

import type {
  FoldedMessage,
  MessagePart,
  TaskStatus,
} from '@service-agent-fold/generated/types';
import { match } from 'ts-pattern';

const NOTIFICATION =
  /<system_notification\b([^>]*)>((?:(?!<\/?system_notification\b)[\s\S])*)<\/system_notification>/g;
const NOTIFICATION_ONLY = new RegExp(
  String.raw`^\s*(?:${NOTIFICATION.source}\s*)+$`
);
/** What Cursor puts around a prompt it writes: when, and what to do next. */
const TIMESTAMP = /^\s*<timestamp>[^<]*<\/timestamp>/;
const USER_QUERY =
  /<user_query>(?:(?!<\/?user_query\b)[\s\S])*<\/user_query>\s*$/;
const SOURCE = /\bsource\s*=\s*"/;
const TASK = /<task>((?:(?!<\/?task\b)[\s\S])*)<\/task>/g;
const TASK_FIELD = /^(kind|status|title):[ \t]*(.*)$/gm;

/** Cursor's status words, as the task statuses a report row knows. */
function taskStatus(word: string | undefined): TaskStatus | null {
  return match(word?.toLowerCase())
    .with('success', 'succeeded', 'completed', () => 'completed' as const)
    .with('error', 'failed', 'failure', () => 'failed' as const)
    .with(
      'cancelled',
      'canceled',
      'aborted',
      'stopped',
      () => 'stopped' as const
    )
    .otherwise(() => null);
}

const OUTCOME: Record<TaskStatus, string> = {
  completed: 'finished',
  failed: 'failed',
  stopped: 'was stopped',
};

/**
 * One `<task>` report as a row. Only the fields before `detail:` are read:
 * the detail is the task's own output and may say anything.
 */
function taskReport(body: string): MessagePart {
  const head = body.split(/^detail:/m)[0] ?? '';
  const fields: Record<string, string> = {};
  for (const [, name, value] of head.matchAll(TASK_FIELD)) {
    fields[name!] ??= value!.trim();
  }
  const status = taskStatus(fields.status);
  const subject = fields.kind === 'subagent' ? 'Subagent' : 'Background task';
  const title = fields.title ? ` "${fields.title}"` : '';
  const outcome = status ? OUTCOME[status] : 'reported back';
  return {
    kind: 'task_notification',
    status,
    summary: `${subject}${title} ${outcome}`,
    event: null,
  };
}

/**
 * A text part as Cursor's notifications, or `undefined` when it is anything
 * else. A notification that names its source stays text, for the card; a
 * sourceless one is task reports, and one with none is not a notification.
 */
function notificationParts(text: string): MessagePart[] | undefined {
  const body = text.replace(TIMESTAMP, '').replace(USER_QUERY, '');
  if (!NOTIFICATION_ONLY.test(body)) return undefined;
  const parts: MessagePart[] = [];
  for (const [whole, attributes, inner] of body.matchAll(NOTIFICATION)) {
    if (SOURCE.test(attributes!)) {
      parts.push({ kind: 'text', text: whole });
      continue;
    }
    const reports = [...inner!.matchAll(TASK)].map(([, task]) =>
      taskReport(task!)
    );
    if (reports.length === 0) return undefined;
    parts.push(...reports);
  }
  return parts;
}

/**
 * The parts to show for a message Cursor wrote, in place of its own, or
 * `undefined` when it is a prompt. Every part must be Cursor's: a prompt a
 * person typed around a pasted notification stays theirs.
 */
export function notificationMessageParts(
  message: FoldedMessage
): MessagePart[] | undefined {
  if (message.author.kind !== 'user' || message.parts.length === 0) {
    return undefined;
  }
  const shown: MessagePart[] = [];
  for (const part of message.parts) {
    const parts =
      part.kind === 'text' ? notificationParts(part.text) : undefined;
    if (!parts) return undefined;
    shown.push(...parts);
  }
  return shown;
}
