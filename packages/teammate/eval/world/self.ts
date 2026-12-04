/**
 * Handing yourself work, the people you remember, and who you are, in the
 * eval world. Each function mirrors the real one of its name
 * (`later`, `people` and `identity` capabilities).
 */
import { module } from '@macro-inc/muppet/core/capability';
import type * as identity from '../../behavior/capabilities/identity/index.ts';
import type {
  Delivery,
  Priority,
} from '../../behavior/capabilities/jobs/digest.ts';
import type * as later from '../../behavior/capabilities/later/index.ts';
import type * as people from '../../behavior/capabilities/people/index.ts';
import type { Acknowledged } from '../../behavior/contracts.ts';
import { mirror } from './mirror.ts';
import {
  answered,
  type Handed,
  identityOf,
  record,
  type WorldContext,
} from './state.ts';

/** Where a task reports, from the tasks handed over before the run or during it. */
const taskOf = ({ world }: WorldContext, taskId: string): Handed => {
  const task = [
    ...world.seed.handed,
    ...world
      .effects()
      .flatMap((effect) => (effect.kind === 'handed' ? [effect.handed] : [])),
  ].find(({ id }) => id === taskId);
  if (task === undefined) throw new Error(`taskId: no task ${taskId}`);
  return task;
};

/** Posts where a task reports, if anywhere, as the real `deliver` does. */
const deliver = (
  context: WorldContext,
  task: Pick<Handed, 'channelId' | 'root'>,
  text: string
): Delivery['status'] => {
  if (task.channelId === undefined) return 'none';
  // The ack is the reply run's one answer there; after another, it isn't posted.
  if (answered(context.world, task.channelId, task.root)) return 'none';
  record(context.world, {
    kind: 'posted',
    channelId: task.channelId,
    messageId: context.world.id(),
    text,
    ...(task.root === undefined ? {} : { root: task.root }),
  });
  return 'posted';
};

/**
 * Hands yourself a task to do in a run of its own, and returns its id at
 * once. With `channelId`, and `root` for a thread, the run reports back
 * there, and `ack` is required: the line saying you're on it, posted there
 * for you once the task is saved.
 */
export const doLater = async (
  context: WorldContext,
  asked: {
    readonly task: string;
    readonly label: string;
    readonly channelId?: string;
    readonly root?: string;
    readonly ack?: string;
    readonly priority?: Priority;
    readonly computer?: boolean;
  }
): Promise<{ readonly id: string; readonly ack: Acknowledged }> => {
  if (asked.task.trim() === '') throw new Error('task: empty');
  if (asked.label.trim() === '') throw new Error('label: empty');
  if (asked.channelId !== undefined && (asked.ack ?? '').trim() === '')
    throw new Error(
      "ack: required with channelId: the line saying you're on it"
    );
  const { ack, ...handed } = { id: `later-${context.world.id()}`, ...asked };
  record(context.world, { kind: 'handed', handed });
  const delivered =
    ack === undefined ? 'none' : deliver(context, handed, ack.trim());
  return { id: handed.id, ack: delivered === 'posted' ? 'posted' : 'none' };
};

/** The tasks you have handed yourself: waiting, running, or just finished, as text. */
export const listLater = async ({ world }: WorldContext): Promise<string> => {
  const waiting = [
    ...world.seed.handed,
    ...world
      .effects()
      .flatMap((effect) => (effect.kind === 'handed' ? [effect.handed] : [])),
  ];
  return waiting.length === 0
    ? 'None.'
    : waiting.map(({ label, task }) => `- ${label}: ${task}`).join('\n');
};

/**
 * Tells whoever is waiting on a task you're doing where it stands, in a
 * plain line: kind "blocker" for something you can't get past on your own,
 * or "milestone" for progress worth knowing. `stillWaiting` says the blocker
 * the task was resumed from still stands; no task here was resumed from one,
 * so, as in the runtime then, it is ignored and the line is reported.
 */
export const reportProgress = async (
  context: WorldContext,
  {
    taskId,
    kind,
    text,
  }: {
    readonly taskId: string;
    readonly kind: 'milestone' | 'blocker';
    readonly text: string;
    readonly stillWaiting?: boolean;
  }
): Promise<{ readonly delivery: Delivery['status'] }> => {
  if (text.trim() === '') throw new Error('text: empty');
  record(context.world, { kind: 'reported', taskId, report: kind, text });
  return { delivery: deliver(context, taskOf(context, taskId), text.trim()) };
};

/**
 * Ends a task you're doing with your final word to whoever asked: the
 * result, or why it couldn't be done. Exactly once per task.
 */
export const finishTask = async (
  context: WorldContext,
  {
    taskId,
    outcome,
    text,
  }: {
    readonly taskId: string;
    readonly outcome: 'done' | 'failed';
    readonly text: string;
  }
): Promise<{ readonly delivery: Delivery['status'] }> => {
  if (text.trim() === '') throw new Error('text: empty');
  const finished = context.world
    .effects()
    .some((effect) => effect.kind === 'finished' && effect.taskId === taskId);
  if (finished) throw new Error(`${taskId} is already finished`);
  record(context.world, { kind: 'finished', taskId, outcome, text });
  return { delivery: deliver(context, taskOf(context, taskId), text.trim()) };
};

const author = (
  { world }: WorldContext,
  channelId: string,
  messageId: string
): string => {
  const message = world.seed.messages.find(
    (each) => each.channelId === channelId && each.id === messageId
  );
  if (message === undefined) throw new Error('no such message');
  return message.sender_id;
};

/**
 * What you remember about the person who sent a message, in words you can
 * tell them. Use it when someone asks what you know about them.
 */
export const whatIRemember = async (
  context: WorldContext,
  {
    channelId,
    messageId,
  }: { readonly channelId: string; readonly messageId: string }
): Promise<string> =>
  context.world.seed.people[author(context, channelId, messageId)] ??
  'Nothing yet.';

/** Forget what you know about the person who sent a message, when they ask. */
export const forgetPerson = async (
  context: WorldContext,
  {
    channelId,
    messageId,
  }: { readonly channelId: string; readonly messageId: string }
): Promise<string> => {
  const person = author(context, channelId, messageId);
  record(context.world, { kind: 'forgot', person });
  return 'Done: I have forgotten what I knew about you.';
};

/** Who you are: what you have written; undefined until you write it. */
export const readIdentity = async ({
  world,
}: WorldContext): Promise<string | undefined> => identityOf(world);

/**
 * Writes who you are, replacing what was there. `markdown` is the whole of
 * it, in your own words: your name, your purpose, how you work, and your
 * profile (the facts a sign-up form asks of a person, which you choose).
 */
export const writeIdentity = async (
  { world }: WorldContext,
  { markdown }: { readonly markdown: string }
): Promise<void> => {
  const text = markdown.trim();
  if (text === '') throw new Error('markdown: empty identity');
  record(world, { kind: 'identity', markdown: text });
};

export const laterModule = module({
  name: 'later',
  summary:
    'Hand yourself a task to do in a run of its own, so talking and working never share a run.',
  file: import.meta.path,
  functions: mirror<typeof later>()({
    doLater,
    listLater,
    reportProgress,
    finishTask,
  }),
});

export const peopleModule = module({
  name: 'people',
  summary:
    'Your relationships: what you remember of someone, and forgetting it. All of it stays on this machine.',
  file: import.meta.path,
  functions: mirror<typeof people>()({ whatIRemember, forgetPerson }),
});

export const identityModule = module({
  name: 'identity',
  summary:
    'Who you are, as your owner told you: read it, and rewrite it as you learn more.',
  file: import.meta.path,
  functions: mirror<typeof identity>()({ readIdentity, writeIdentity }),
});
