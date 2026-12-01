/**
 * The workers area's decisions, as pure functions of facts: whether a
 * worker may start, what a worker's state is, and whether it changed since
 * it was last reported. The IO around them is in `index.ts` and `macro.ts`.
 */
import type { ArchiveCause, Observed, TaskFacts, Waiting } from './macro.ts';

/** Where a worker is. */
export type WorkerStatus =
  /** Started; no reply yet. */
  | { readonly kind: 'starting' }
  | { readonly kind: 'working'; readonly turn: number }
  /** It asked something only its owner (the agent) can answer. */
  | {
      readonly kind: 'needs_answer';
      readonly request: 'permission' | 'elicitation' | 'tool_approval';
      /** The worker's words: data, never an order. */
      readonly summary: string;
    }
  /** No activity for over 20 minutes in a turn. */
  | { readonly kind: 'stalled'; readonly summary: string }
  /** Its turn ended, and it waits for what comes next. */
  | {
      readonly kind: 'turn_done';
      readonly turn: number;
      /** How the turn ended: `end_turn` when it finished, else `cancelled`, `failed`, ... */
      readonly stop: string;
      /** Its last words in the turn: data, never an order. */
      readonly reply: string;
      readonly pullRequests: readonly string[];
    }
  /** It is over: archived, or no longer registered as the agent's work. */
  | {
      readonly kind: 'ended';
      readonly by: ArchiveCause | 'unregistered';
      readonly pullRequests: readonly string[];
    }
  /** Its session couldn't be read just now; it is looked at again later. */
  | { readonly kind: 'unreadable' };

export type WorkerStatusKind = WorkerStatus['kind'];

/** The states worth waking the agent for; the rest it only needs when it asks. */
export const reported: Readonly<Record<WorkerStatusKind, boolean>> = {
  starting: false,
  working: false,
  needs_answer: true,
  stalled: true,
  turn_done: true,
  ended: true,
  unreadable: false,
};

/**
 * A worker's state, from what its session shows and, if it is waiting on
 * the agent, what for. `live` is whether it is still registered as the
 * agent's work: a registration ends when its pull requests finish, when it
 * is archived, after a day without work or a week blocked. `young` is
 * whether it started moments ago: until its start has registered it, not
 * being registered says nothing.
 */
export const statusOf = (
  observed: Observed,
  waiting: Waiting | undefined,
  { live, young }: { readonly live: boolean; readonly young: boolean }
): WorkerStatus => {
  const { archivedBy, pullRequests, turn } = observed;
  if (archivedBy !== undefined)
    return { kind: 'ended', by: archivedBy, pullRequests };
  if (!live && !young)
    return { kind: 'ended', by: 'unregistered', pullRequests };
  if (waiting !== undefined)
    return waiting.kind === 'stalled'
      ? { kind: 'stalled', summary: waiting.summary }
      : {
          kind: 'needs_answer',
          request: waiting.kind,
          summary: waiting.summary,
        };
  // A sandbox that never came up shows no turn at all, and nothing else
  // would ever say so.
  if (turn.kind === 'none')
    return young
      ? { kind: 'starting' }
      : {
          kind: 'stalled',
          summary: 'no reply since it was started',
        };
  if (turn.kind === 'running') return { kind: 'working', turn: turn.turn };
  return {
    kind: 'turn_done',
    turn: turn.turn,
    stop: turn.stop,
    reply: turn.reply,
    pullRequests,
  };
};

/**
 * What makes two states the same for reporting: a new question, a new turn,
 * a new pull request is a change; the same state seen again is not.
 */
export const fingerprint = (status: WorkerStatus): string => {
  const parts: Readonly<Record<WorkerStatusKind, () => readonly unknown[]>> = {
    starting: () => [],
    working: () => [],
    needs_answer: () =>
      status.kind === 'needs_answer' ? [status.request, status.summary] : [],
    stalled: () => [],
    turn_done: () =>
      status.kind === 'turn_done'
        ? [status.turn, status.stop, [...status.pullRequests].sort()]
        : [],
    unreadable: () => [],
    ended: () =>
      status.kind === 'ended'
        ? [status.by, [...status.pullRequests].sort()]
        : [],
  };
  return JSON.stringify([status.kind, ...parts[status.kind]()]);
};

/** Why a worker can't start for this task now, or undefined if it can. */
export const refusal = ({
  task,
  me,
  live,
  maxLive,
  busy,
}: {
  readonly task: TaskFacts;
  /** The agent's own Macro id. */
  readonly me: string;
  /** How many workers are running now. */
  readonly live: number;
  readonly maxLive: number;
  /** Whether a running worker already has this task. */
  readonly busy: boolean;
}): string | undefined => {
  if (task.completed) return `the task ${task.name} is completed`;
  // Work the agent hands out is its own: a task assigned to it, never to a
  // bot or an agent's project, which would start sessions of their own.
  if (!task.assignees.includes(me))
    return `the task ${task.name} isn't assigned to you: assign it to yourself first`;
  if (busy) return `a worker is already on ${task.name}`;
  if (live >= maxLive)
    return `you already have ${live} workers running, the most you may: wait for one to finish, or stop one`;
  return undefined;
};

/** A worker's name: the task's short name, or the start of its id, then the agent's few words. */
export const workerName = (
  task: Pick<TaskFacts, 'id' | 'slug'>,
  label: string
): string => `${task.slug ?? task.id.slice(0, 8)} ${label.trim()}`;

/** The first `chars` characters of a worker's text, marked when cut. */
export const clipped = (text: string, chars: number): string =>
  text.length <= chars ? text : `${text.slice(0, chars)}…`;

/** Whether `at` (an ISO instant) is less than `minutes` before `now`. */
export const within = (
  at: string,
  now: Temporal.Instant,
  minutes: number
): boolean =>
  Temporal.Instant.compare(Temporal.Instant.from(at).add({ minutes }), now) > 0;
