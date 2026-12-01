/** A fake Macro for the workers area: tasks and coding sessions in memory, with a clock that moves only when told. */
import { passthrough } from '../../../agent/claude.ts';
import { log as makeLog } from '../../../context/log.ts';
import { fixedClock, join, memoryDisk } from '../../../context/test/fakes.ts';
import type { WorkersContext } from '../index.ts';
import type {
  Answer,
  Coding,
  Observed,
  OwnCoder,
  Pending,
  TaskFacts,
  Turn,
  Waiting,
} from '../macro.ts';
import { diskRecords } from '../records.ts';

export const me = 'macro|agent@example.com';
export const owner = 'macro|owner@example.com';

export const task = (overrides: Partial<TaskFacts> = {}): TaskFacts => ({
  id: '0190aaaa-0000-7000-8000-000000000001',
  name: 'Fix the login redirect',
  slug: 'DB-245',
  assignees: [me],
  completed: false,
  url: 'https://macro.com/app/task/0190aaaa-0000-7000-8000-000000000001',
  ...overrides,
});

type Session = {
  prompt: string;
  bot: string;
  pending: Pending[];
  answered: { request: Pending; answer: Answer }[];
  adopted?: { taskId: string; name: string; owner: string };
  registered: boolean;
  archivedBy?: Observed['archivedBy'];
  pullRequests: string[];
  turn: Turn;
  told: string[];
};

export const rig = (start = '2026-12-01T20:00:00Z') => {
  const clock = fixedClock(start);
  const disk = memoryDisk();
  const tasks = new Map<string, TaskFacts>([[task().id, task()]]);
  const sessions = new Map<string, Session>();
  const waiting: Waiting[] = [];
  const comments: { taskId: string; text: string }[] = [];
  const watch = { on: false };
  /** The agent's own coding agent on its computer. */
  const computer: { coder: OwnCoder } = { coder: { kind: 'none' } };
  let ids = 0;
  const failures: {
    /** The next create throws after (`made`) or before (`lost`) making the session, or is refused. */
    create: 'made' | 'made-5xx' | 'lost' | 'refused' | undefined;
    /** Every existence check throws. */
    exists: boolean;
    adopt: boolean;
  } = { create: undefined, exists: false, adopt: false };
  const session = (id: string): Session => {
    const found = sessions.get(id);
    if (found === undefined)
      throw Object.assign(new Error('not found'), { status: 404 });
    return found;
  };
  const coding: Coding = {
    task: async (id) => {
      const found = tasks.get(id);
      if (found === undefined) throw new Error('not found');
      return found;
    },
    live: async () =>
      [...sessions.entries()]
        .filter(([, value]) => value.registered)
        .map(([id]) => id),
    ownCoder: async () => computer.coder,
    create: async ({ sessionId, prompt, bot }) => {
      const failing = failures.create;
      failures.create = undefined;
      if (failing === 'lost') throw new Error('socket hang up');
      if (failing === 'refused')
        throw Object.assign(new Error('refused'), { status: 422 });
      sessions.set(sessionId, {
        prompt,
        bot,
        pending: [],
        answered: [],
        registered: false,
        pullRequests: [],
        turn: { kind: 'none' },
        told: [],
      });
      if (failing === 'made') throw new Error('socket hang up');
      if (failing === 'made-5xx')
        throw Object.assign(new Error('timed out'), { status: 504 });
    },
    exists: async (id) => {
      if (failures.exists) throw new Error('unreachable');
      return sessions.has(id);
    },
    adopt: async (id, worker) => {
      if (failures.adopt) throw new Error('link refused');
      const found = session(id);
      found.adopted = worker;
      found.registered = true;
    },
    observe: async (id) => {
      const found = session(id);
      return {
        archivedBy: found.archivedBy,
        pullRequests: found.pullRequests,
        turn: found.turn,
      };
    },
    waiting: async () => waiting,
    tell: async (id, text) => {
      session(id).told.push(text);
    },
    pending: async (id) => session(id).pending,
    respond: async (id, request, answer) => {
      const found = session(id);
      found.answered.push({ request, answer });
      found.pending = found.pending.filter((item) => item !== request);
    },
    stop: async (id) => {
      const found = session(id);
      found.archivedBy = 'user';
      found.registered = false;
    },
    comment: async (taskId, text) => {
      comments.push({ taskId, text });
    },
    sessionUrl: async (id) => `https://macro.com/app/agent/${id}`,
  };
  const context: WorkersContext = {
    workers: {
      coding,
      records: diskRecords({
        disk,
        join,
        started: 'state/memory/workers/started',
        seen: 'state/run/workers/seen',
        stops: 'state/run/workers/stopped',
      }),
      watching: {
        ensure: async () => {
          watch.on = true;
        },
        stop: async () => {
          watch.on = false;
        },
      },
      newId: () => {
        ids += 1;
        return `0190bbbb-0000-7000-8000-${String(ids).padStart(12, '0')}`;
      },
    },
    config: { me, owner, identity: { name: 'Ada', email: 'ada@example.com' } },
    clock,
    log: makeLog({ directory: 'state/log/agent', join, disk, clock }),
    trace: passthrough,
  };
  return {
    context,
    clock,
    disk,
    tasks,
    sessions,
    session,
    waiting,
    comments,
    watch,
    failures,
    computer,
  };
};
