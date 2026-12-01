import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import type { Base } from '../../context/index.ts';
import type { Chat } from '../chat/macro.ts';
import type { Receipts } from '../chat/receipts.ts';
import { later, type Post } from './index.ts';
import { tasks as taskRecords } from './tasks.ts';

/** The owner of the later area's state. */
const owner = 'later';
const tasksDirectory = 'tasks';

/** The later area's context: `work`, which the chat and calls areas hand tasks to, and the tasks' records. */
export const laterContext = (
  {
    clock,
    trace,
    disk,
    join,
    state,
    wakeOrigin,
    seals,
  }: Pick<
    Base,
    'clock' | 'trace' | 'disk' | 'join' | 'wakeOrigin' | 'seals'
  > & {
    readonly state: Pick<Base['state'], 'run'>;
  },
  schedules: Pick<Schedules, 'set' | 'list'>,
  chat: Pick<Chat, 'send' | 'reply'>,
  receipts: Pick<Receipts, 'record'>
) => {
  const tasks = taskRecords({
    disk,
    join,
    directory: join(state.run(owner), tasksDirectory),
    clock,
    id: () => crypto.randomUUID(),
  });
  // A thread's reply, or a top-level post: where the task was asked. Its
  // receipt is the wake's like any other send, so a reply run whose only
  // answer was the acknowledgement counts as having answered.
  const post: Post = async ({ channelId, root }, text) => {
    const posted =
      root === undefined
        ? await chat.send(channelId, text)
        : await chat.reply(channelId, root, text);
    await receipts.record({
      kind: root === undefined ? 'post' : 'reply',
      channelId,
      messageId: posted.messageId,
      ...(root === undefined ? {} : { root }),
    });
    return posted;
  };
  return behavior().decorate({
    tasks,
    running: new Set<string>(),
    locks: new Map<string, Promise<unknown>>(),
    post,
    work: later({
      schedules,
      clock,
      id: () => crypto.randomUUID(),
      tasks,
      post,
      trace,
      current: wakeOrigin,
      seals,
    }),
  });
};

export type LaterArea = ContextOf<ReturnType<typeof laterContext>>;
