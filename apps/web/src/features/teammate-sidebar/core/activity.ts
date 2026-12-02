import type { TeammateWorkLogEntry } from '@service-agent-harness/teammate-work-log';
import { format } from 'date-fns';
import { match } from 'ts-pattern';
import { z } from 'zod';

/**
 * The work-log kinds the Activity pane reads (`WorkLogKind` in
 * crates/teammate_work_log, plus `job`, which the job runner writes).
 */
export const ACTIVITY_KINDS = [
  'note',
  'takeOver',
  'handBack',
  'captcha',
  'signIn',
  'selfChange',
  'revertRequested',
  'tests',
  'job',
] as const;

export type ActivityKind = (typeof ACTIVITY_KINDS)[number];

const kindSchema = z.enum(ACTIVITY_KINDS);

const selfChangeDetail = z.object({
  cause: z.string(),
  files: z.array(
    z.object({
      path: z.string(),
      before: z.string().nullable().optional(),
      after: z.string().nullable().optional(),
    })
  ),
});

const revertRequestedDetail = z.object({ selfChange: z.string() });

const testsDetail = z.object({
  outcome: z.enum(['passed', 'failed', 'untested']),
  failing: z.array(z.string()),
  reason: z.string().optional(),
});

const jobDetail = z.object({
  event: z.enum(['started', 'finished', 'failed', 'blocked']),
});

/** How a line reads at a glance: good, bad, waiting on a person, or neutral. */
export type ActivityTone = 'neutral' | 'done' | 'failed' | 'waiting';

/** One line of the pane, from a work-log row. */
export type ActivityLine = {
  id: string;
  kind: ActivityKind;
  at: string;
  taskId?: string;
  summary: string;
  tone: ActivityTone;
  links: { entityType: string; entityId: string }[];
  /** Self changes: the files it changed. */
  files: string[];
  /** Tests: the failing tests, or why they didn't run. */
  notes: string[];
  /** A self change whose revert someone has asked for. */
  revertAsked: boolean;
};

/** A row of a known kind whose detail this build couldn't read. */
export type UnreadDetail = { id: string; kind: ActivityKind };

/** What the reader made of a page: the lines, and what it couldn't read. */
export type ParsedActivity = {
  lines: ActivityLine[];
  /** Kinds this build doesn't know (a newer harness); never silently dropped. */
  skippedKinds: string[];
  /** Rows shown from their summary alone because their detail didn't parse. */
  unreadDetails: UnreadDetail[];
};

/** What a row's detail adds to its line, or `undefined` if it didn't parse. */
type DetailFacts = Pick<ActivityLine, 'tone' | 'files' | 'notes'>;

const PLAIN: DetailFacts = { tone: 'neutral', files: [], notes: [] };

function detailFacts(
  kind: Exclude<ActivityKind, 'revertRequested'>,
  detail: unknown
): DetailFacts | undefined {
  return match(kind)
    .with('note', 'takeOver', 'handBack', 'signIn', () => PLAIN)
    .with('captcha', (): DetailFacts => ({ ...PLAIN, tone: 'waiting' }))
    .with('selfChange', () => {
      const parsed = selfChangeDetail.safeParse(detail);
      if (!parsed.success) return undefined;
      return { ...PLAIN, files: parsed.data.files.map((file) => file.path) };
    })
    .with('tests', () => {
      const parsed = testsDetail.safeParse(detail);
      if (!parsed.success) return undefined;
      const { outcome, failing, reason } = parsed.data;
      return {
        ...PLAIN,
        tone: match(outcome)
          .with('passed', (): ActivityTone => 'done')
          .with('failed', (): ActivityTone => 'failed')
          .with('untested', (): ActivityTone => 'waiting')
          .exhaustive(),
        notes: reason ? [reason] : failing,
      };
    })
    .with('job', () => {
      const parsed = jobDetail.safeParse(detail);
      if (!parsed.success) return undefined;
      return {
        ...PLAIN,
        tone: match(parsed.data.event)
          .with('started', (): ActivityTone => 'neutral')
          .with('finished', (): ActivityTone => 'done')
          .with('failed', (): ActivityTone => 'failed')
          .with('blocked', (): ActivityTone => 'waiting')
          .exhaustive(),
      };
    })
    .exhaustive();
}

/**
 * The pane's lines from work-log rows, newest first as the log reads. A
 * revert request isn't a line of its own: it marks the self change it asks
 * about. Kinds this build doesn't know are left out and named in
 * `skippedKinds`; a known row whose detail doesn't parse is shown from its
 * summary and named in `unreadDetails`, for the caller to record.
 */
export function parseActivity(
  entries: readonly TeammateWorkLogEntry[]
): ParsedActivity {
  const skippedKinds: string[] = [];
  const unreadDetails: UnreadDetail[] = [];
  const revertAsked = new Set<string>();
  const lines: ActivityLine[] = [];
  for (const entry of entries) {
    const kind = kindSchema.safeParse(entry.kind);
    if (!kind.success) {
      if (!skippedKinds.includes(entry.kind)) skippedKinds.push(entry.kind);
      continue;
    }
    if (kind.data === 'revertRequested') {
      const parsed = revertRequestedDetail.safeParse(entry.detail);
      if (parsed.success) revertAsked.add(parsed.data.selfChange);
      else unreadDetails.push({ id: entry.id, kind: kind.data });
      continue;
    }
    const facts = detailFacts(kind.data, entry.detail);
    if (!facts) unreadDetails.push({ id: entry.id, kind: kind.data });
    lines.push({
      id: entry.id,
      kind: kind.data,
      at: entry.occurredAt,
      taskId: entry.taskId ?? undefined,
      summary: entry.summary,
      links: entry.links,
      ...(facts ?? PLAIN),
      revertAsked: false,
    });
  }
  return {
    lines: lines.map((line) =>
      revertAsked.has(line.id) ? { ...line, revertAsked: true } : line
    ),
    skippedKinds,
    unreadDetails,
  };
}

/** One card: a task's lines, or the teammate's own lines on one day. */
export type ActivityGroup =
  | { kind: 'task'; taskId: string; lines: ActivityLine[] }
  | { kind: 'day'; day: string; lines: ActivityLine[] };

/**
 * Cards in the order their newest line arrived: one per task (D17, the task
 * journal), and the lines outside any task by the viewer's day.
 */
export function groupActivity(lines: readonly ActivityLine[]): ActivityGroup[] {
  const dayOf = (at: string) => format(new Date(at), 'yyyy-MM-dd');
  const groups: ActivityGroup[] = [];
  const byKey = new Map<string, ActivityGroup>();
  for (const line of lines) {
    const key = line.taskId ? `task:${line.taskId}` : `day:${dayOf(line.at)}`;
    let group = byKey.get(key);
    if (!group) {
      group = line.taskId
        ? { kind: 'task', taskId: line.taskId, lines: [] }
        : { kind: 'day', day: dayOf(line.at), lines: [] };
      byKey.set(key, group);
      groups.push(group);
    }
    group.lines.push(line);
  }
  return groups;
}
