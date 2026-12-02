import type { TeammateWorkLogEntry } from '@service-agent-harness/teammate-work-log';
import { format } from 'date-fns';
import { z } from 'zod';

/** The work-log kinds the Activity pane shows. Updates are never shown. */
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
  'budgetReached',
] as const;

export type ActivityKind = (typeof ACTIVITY_KINDS)[number];

const kindSchema = z.enum(ACTIVITY_KINDS);

const selfChangeDetail = z.object({
  cause: z.string().optional(),
  files: z
    .array(
      z.object({
        path: z.string(),
        before: z.string().nullable().optional(),
        after: z.string().nullable().optional(),
      })
    )
    .default([]),
});

const revertRequestedDetail = z.object({ selfChange: z.string() });

const testsDetail = z.object({
  outcome: z.enum(['passed', 'failed', 'untested']).optional(),
  failing: z.array(z.string()).default([]),
  reason: z.string().optional(),
});

const jobDetail = z.object({
  event: z.enum(['started', 'finished', 'failed', 'blocked']).optional(),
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

/** What the reader made of a page: the lines, and the kinds it left out. */
export type ParsedActivity = {
  lines: ActivityLine[];
  /** Kinds this build doesn't know (a newer harness); never silently dropped. */
  skippedKinds: string[];
};

function toneOf(kind: ActivityKind, detail: unknown): ActivityTone {
  if (kind === 'captcha' || kind === 'budgetReached') return 'waiting';
  if (kind === 'tests') {
    const parsed = testsDetail.safeParse(detail);
    if (!parsed.success) return 'neutral';
    if (parsed.data.outcome === 'passed') return 'done';
    if (parsed.data.outcome === 'failed') return 'failed';
    return 'waiting';
  }
  if (kind === 'job') {
    const parsed = jobDetail.safeParse(detail);
    if (!parsed.success) return 'neutral';
    if (parsed.data.event === 'finished') return 'done';
    if (parsed.data.event === 'failed') return 'failed';
    if (parsed.data.event === 'blocked') return 'waiting';
  }
  return 'neutral';
}

/**
 * The pane's lines from work-log rows, newest first as the log reads. A
 * revert request isn't a line of its own: it marks the self change it asks
 * about. Kinds this build doesn't know are left out and named in
 * `skippedKinds`, for the caller to record.
 */
export function parseActivity(
  entries: readonly TeammateWorkLogEntry[]
): ParsedActivity {
  const skippedKinds: string[] = [];
  const revertAsked = new Set<string>();
  for (const entry of entries) {
    if (entry.kind !== 'revertRequested') continue;
    const parsed = revertRequestedDetail.safeParse(entry.detail);
    if (parsed.success) revertAsked.add(parsed.data.selfChange);
  }

  const lines: ActivityLine[] = [];
  for (const entry of entries) {
    const kind = kindSchema.safeParse(entry.kind);
    if (!kind.success) {
      if (!skippedKinds.includes(entry.kind)) skippedKinds.push(entry.kind);
      continue;
    }
    if (kind.data === 'revertRequested') continue;
    const self =
      kind.data === 'selfChange'
        ? selfChangeDetail.safeParse(entry.detail)
        : undefined;
    const tests =
      kind.data === 'tests' ? testsDetail.safeParse(entry.detail) : undefined;
    lines.push({
      id: entry.id,
      kind: kind.data,
      at: entry.occurredAt,
      taskId: entry.taskId ?? undefined,
      summary: entry.summary,
      tone: toneOf(kind.data, entry.detail),
      links: entry.links,
      files: self?.success ? self.data.files.map((file) => file.path) : [],
      notes: tests?.success
        ? tests.data.reason
          ? [tests.data.reason]
          : tests.data.failing
        : [],
      revertAsked: revertAsked.has(entry.id),
    });
  }
  return { lines, skippedKinds };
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
