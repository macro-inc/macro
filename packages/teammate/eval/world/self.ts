/**
 * Handing yourself work, the people you remember, and who you are, in the
 * eval world. Each function mirrors the real one of its name
 * (`later`, `people` and `identity` capabilities).
 */
import { module } from '@macro-inc/muppet/core/capability';
import type * as identity from '../../behavior/capabilities/identity/index.ts';
import type * as later from '../../behavior/capabilities/later/index.ts';
import type * as people from '../../behavior/capabilities/people/index.ts';
import { mirror } from './mirror.ts';
import { record, type WorldContext } from './state.ts';

/**
 * Hand yourself a task, done in a run of its own soon after this one.
 *
 * `task` stands alone: what was asked, by whom, the facts you found, and what
 * done looks like. `label` is a few words for logs. With `channelId` (and
 * `root` outside DMs) the run that does it reports back there.
 */
export const doLater = async (
  { world }: WorldContext,
  asked: {
    readonly task: string;
    readonly label: string;
    readonly channelId?: string;
    readonly root?: string;
  }
): Promise<{ readonly id: string }> => {
  if (asked.task.trim() === '') throw new Error('task: empty');
  if (asked.label.trim() === '') throw new Error('label: empty');
  const handed = { id: world.id(), ...asked };
  record(world, { kind: 'handed', handed });
  return { id: handed.id };
};

/** The tasks you have handed yourself that haven't started yet, as text. */
export const listLater = async ({ world }: WorldContext): Promise<string> => {
  const waiting = [
    ...world.seed.handed,
    ...world.effects.flatMap((effect) =>
      effect.kind === 'handed' ? [effect.handed] : []
    ),
  ];
  return waiting.length === 0
    ? 'None.'
    : waiting.map(({ label, task }) => `- ${label}: ${task}`).join('\n');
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
}: WorldContext): Promise<string | undefined> => world.identity;

/**
 * Writes who you are, replacing what was there. `markdown` is the whole of
 * it, in your own words: your name, your purpose, how you work.
 */
export const writeIdentity = async (
  { world }: WorldContext,
  { markdown }: { readonly markdown: string }
): Promise<void> => {
  const text = markdown.trim();
  if (text === '') throw new Error('markdown: empty identity');
  world.identity = text;
  record(world, { kind: 'identity', markdown: text });
};

export const laterModule = module({
  name: 'later',
  summary:
    'Hand yourself a task to do in a run of its own, so talking and working never share a run.',
  file: import.meta.path,
  functions: mirror<typeof later>()({ doLater, listLater }),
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
