import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import type { Base } from '../../context/index.ts';
import type { Chat } from '../chat/macro.ts';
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
  }: Pick<Base, 'clock' | 'trace' | 'disk' | 'join' | 'state'>,
  schedules: Pick<Schedules, 'set' | 'list'>,
  chat: Pick<Chat, 'send' | 'reply'>
) => {
  const tasks = taskRecords({
    disk,
    join,
    directory: join(state.run(owner), tasksDirectory),
    clock,
    id: () => crypto.randomUUID(),
  });
  // A thread's reply, or a top-level post: where the task was asked.
  const post: Post = ({ channelId, root }, text) =>
    root === undefined
      ? chat.send(channelId, text)
      : chat.reply(channelId, root, text);
  return behavior().decorate({
    tasks,
    running: new Set<string>(),
    post,
    work: later({
      schedules,
      clock,
      id: () => crypto.randomUUID(),
      tasks,
      post,
      trace,
    }),
  });
};

export type LaterArea = ContextOf<ReturnType<typeof laterContext>>;
