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
 * Only a message nobody sent is read this way: the fold records no user for
 * a run Cursor started, and a person's prompt is never hidden for looking
 * like one.
 */

import type {
  FoldedMessage,
  MessagePart,
  TaskStatus,
} from '@service-agent-fold/generated/types';
import { match } from 'ts-pattern';

const NOTIFICATION =
  /<system_notification\b((?:[^>"]|"[^"]*")*)>((?:(?!<\/?system_notification\b)[\s\S])*)<\/system_notification>/g;
const NOTIFICATION_ONLY = new RegExp(
  String.raw`^\s*(?:${NOTIFICATION.source}\s*)+$`
);
/** An opening tag's attributes; a quoted value may hold `>`. */
const ATTRIBUTE = /([\w.:-]+)\s*=\s*"[^"]*"/g;
const hasSource = (attributes: string) =>
  [...attributes.matchAll(ATTRIBUTE)].some(([, name]) => name === 'source');
/** What Cursor puts around a prompt it writes: when, and what to do next. */
const TIMESTAMP = /^\s*<timestamp>[^<]*<\/timestamp>/;
const USER_QUERY =
  /<user_query>(?:(?!<\/?user_query\b)[\s\S])*<\/user_query>\s*$/;
/**
 * A report of finished work: a sourceless notification. It runs to the last
 * closing tag, because a task's detail is its own output and may quote one.
 */
const TASK_REPORT =
  /^\s*<system_notification>([\s\S]*)<\/system_notification>\s*$/;
const TASK_FIELD = /^(kind|status|title):[ \t]*(.*)$/;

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

function taskRow(fields: Record<string, string>): MessagePart {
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
 * The rows for a notification's `<task>` reports. Only a task's fields
 * before `detail:` are read, and a task ends at a `</task>` line followed by
 * the next `<task>` or the end: the detail is the task's own output and may
 * quote either tag. Output that quotes a `</task>` line right before a
 * `<task>` line still splits the report: the text alone cannot tell them
 * apart, and the cost is one extra row.
 */
function taskRows(body: string): MessagePart[] {
  const lines = body
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '');
  const rows: MessagePart[] = [];
  let fields: Record<string, string> | undefined;
  let inDetail = false;
  for (const [index, line] of lines.entries()) {
    if (!fields) {
      if (line === '<task>') {
        fields = {};
        inDetail = false;
      }
      continue;
    }
    const after = lines[index + 1];
    if (line === '</task>' && (after === undefined || after === '<task>')) {
      rows.push(taskRow(fields));
      fields = undefined;
      continue;
    }
    if (inDetail) continue;
    if (line.startsWith('detail:')) {
      inDetail = true;
      continue;
    }
    const field = TASK_FIELD.exec(line);
    if (field) fields[field[1]!] ??= field[2]!.trim();
  }
  return fields ? [] : rows;
}

/**
 * A text part as Cursor's notifications, or `undefined` when it is anything
 * else. A notification that names its source stays text, for the card. A
 * report of finished tasks becomes their rows, but only in a message nobody
 * sent: a person's prompt is never hidden for looking like one.
 */
function notificationParts(
  text: string,
  nobodySent: boolean
): MessagePart[] | undefined {
  // Only Cursor's own prompt loses its wrapper: a person's query stays.
  const body = nobodySent
    ? text.replace(TIMESTAMP, '').replace(USER_QUERY, '')
    : text;
  const report = nobodySent ? TASK_REPORT.exec(body) : null;
  if (report) {
    const rows = taskRows(report[1]!);
    if (rows.length > 0) return rows;
  }
  if (!NOTIFICATION_ONLY.test(body)) return undefined;
  const parts: MessagePart[] = [];
  for (const [whole, attributes] of body.matchAll(NOTIFICATION)) {
    if (!hasSource(attributes!)) return undefined;
    parts.push({ kind: 'text', text: whole });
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
  const nobodySent = message.author.userId === null;
  const shown: MessagePart[] = [];
  for (const part of message.parts) {
    const parts =
      part.kind === 'text'
        ? notificationParts(part.text, nobodySent)
        : undefined;
    if (!parts) return undefined;
    shown.push(...parts);
  }
  return shown;
}
