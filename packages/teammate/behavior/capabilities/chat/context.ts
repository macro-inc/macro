import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { channel } from '@macro-inc/muppet/core/event';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import type { Base } from '../../context/index.ts';
import { batches } from '../../context/stream.ts';
import type { Conversation, Queued } from './entry.ts';
import { history } from './history.ts';
import { bounded, sharpShrink } from './image.ts';
import { Screen } from './listen.ts';
import { sdkChat } from './macro.ts';
import { observeOutgoing, recordOutgoing } from './outgoing.ts';
import { receipts } from './receipts.ts';
import { typing } from './typing.ts';

/** The owner of chat's state directories. */
export const owner = 'chat';

const historyDirectory = 'history';
/** The screen's file, in the agent's repository: the agent tunes it. */
const configDirectory = 'config';
const screenFile = 'screen.json';
const queueDirectory = 'queue';
const receiptsDirectory = 'receipts';
/** Where every process files and reads its wakes' send receipts. */
export const receiptsDirectoryOf = (
  state: Pick<Base['state'], 'run'>,
  join: Base['join']
): string => join(state.run(owner), receiptsDirectory);

/** Where a script's process finds the wake it runs in (index.ts sets it). */
const wakeVariable = 'MUPPET_WAKE_ID';
const reconnectSpan = 'chat.events.reconnect';

/** The longest a `chat.events.reconnect` span stays open: one never ended is never exported. */
const longestOutageSpan = 60_000;

/**
 * Times the events stream's outages: each drop is a `chat.events.reconnect`
 * span from the drop until the stream opens again (`chat.events.reopened`),
 * or for at most `longest` ms while it stays down, so an outage that never
 * ends (or a process stopped during one) is still exported. It carries how
 * many drops there have been in this process, so a flapping stream shows as
 * a rising count. Messages posted until it reopens are missed unless
 * resynced.
 */
export const streamOutages = (trace: Trace, longest = longestOutageSpan) => {
  let drops = 0;
  let reopened: (() => void) | undefined;
  return {
    dropped: (): void => {
      reopened?.();
      drops += 1;
      const count = drops;
      const open = Promise.withResolvers<boolean>();
      reopened = () => open.resolve(true);
      const timer = setTimeout(() => open.resolve(false), longest);
      timer.unref?.();
      void trace(reconnectSpan, async (span) => {
        span.set('chat.events.reconnects', count);
        span.set('chat.events.reopened', await open.promise);
        clearTimeout(timer);
      });
    },
    opened: (): void => {
      reopened?.();
      reopened = undefined;
    },
  };
};

/** Where the incoming stream left off, so a restart resumes it. */
const cursorName = 'stream-cursor.json';
const StreamCursor = z.object({
  eventId: z.string().optional(),
  at: z.string(),
});

/** The largest picture a message carries. */
export const mostPictureBytes = 20 * 1024 * 1024;

const pngSignature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

export const readPicture = async (
  path: string
): Promise<Uint8Array<ArrayBuffer>> => {
  const file = Bun.file(path);
  if (file.size > mostPictureBytes)
    throw new Error(
      `${path} is over ${mostPictureBytes / 1024 / 1024} MB, the most a message carries`
    );
  const bytes = await file.bytes();
  if (pngSignature.some((byte, index) => bytes[index] !== byte))
    throw new Error(`${path} is not a PNG: send a screenshot you took`);
  return bytes;
};

/** What chat adds to the agent's context: Macro, what it remembers of conversations, and who is waiting on it. */
export const chatContext = (
  { macro, config, state, join, disk, log, trace, clock, effects }: Base,
  /** The agent's function names, from its catalog once it is built. */
  toolNames: () => Iterable<string> = () => []
) => {
  const cursorFile = join(state.run(owner), cursorName);
  const sdk = sdkChat({
    macro,
    myName: config.identity.name,
    trace,
    stream: streamOutages(trace),
    cursor: {
      read: async () => {
        const text = await disk.read(cursorFile);
        if (text === undefined) return undefined;
        // A file that isn't a cursor throws: the catch-up then reads the
        // whole window, not nothing.
        return StreamCursor.parse(JSON.parse(text));
      },
      write: (cursor) => disk.write(cursorFile, JSON.stringify(cursor)),
    },
  });
  const chat = {
    ...sdk,
    ...recordOutgoing(observeOutgoing(sdk, log, toolNames), effects),
  };
  const unanswered = channel<Conversation>();
  const screenPath = join(config.root, configDirectory, screenFile);
  return behavior<Base>().decorate({
    chat,
    typing: typing({ send: chat.typing }),
    /** Fits an attached image for the model. */
    shrinkImage: bounded(sharpShrink),
    /** A screenshot's bytes, to send: a PNG no bigger than `mostPictureBytes`. */
    readPicture: readPicture,
    history: history({
      directory: join(state.private(owner), historyDirectory),
      queue: join(state.run(owner), queueDirectory),
      join,
      disk,
    }),
    // Read on every judgment, so the agent's tuning of the screen takes
    // effect without a restart. A file that is missing or no longer holds a
    // screen throws; judge then falls back to "is the agent in this thread",
    // and DMs and mentions never read it.
    relevanceScreen: async (): Promise<Screen> => {
      const text = await disk.read(screenPath);
      if (text === undefined) throw new Error(`no screen at ${screenPath}`);
      return Screen.parse(JSON.parse(text));
    },
    /** Messages waiting for a reply, batched by conversation. */
    waiting: batches<Queued>(),
    /** Conversations a reply run failed to answer. The later area hands them to a run of their own. */
    unanswered,
    /** What this process's wake sent, on disk, for the process that woke it to read back. */
    receipts: receipts({
      disk,
      join,
      directory: receiptsDirectoryOf(state, join),
      clock,
      wakeId: process.env[wakeVariable],
      id: () => crypto.randomUUID(),
    }),
  });
};

export type ChatContext = ContextOf<ReturnType<typeof chatContext>>;
