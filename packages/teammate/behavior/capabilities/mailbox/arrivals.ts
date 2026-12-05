/**
 * Mail arriving in the agent's own mailbox, as a stream of arrivals: each
 * `mail.received` event, and on every (re)open of the stream, the arrivals
 * Macro recorded since the cursor, which covers events missed while the
 * stream was down. Only Macro decides what wakes the agent: nothing outside
 * its arrivals ever does. The ledger remembers which messages were handled,
 * so a repeated event, a replay or a catch-up never wakes the agent twice
 * for one message.
 */
import { z } from 'zod';
import { type Disk, readJson, writeJson } from '../../context/disk.ts';
import { pushed } from '../../context/stream.ts';
import { linkKeys } from './links.ts';
import {
  type Arrival,
  arrivalsPage,
  type MailArrivals,
  type MailEvents,
} from './macro.ts';

/**
 * How many handled message ids the ledger keeps, newest last. The cursor
 * moves only when a catch-up runs, so this covers the mail handled from
 * live events between two (re)opens of the stream.
 */
export const handledKept = 1000;

const Stored = z.object({
  ids: z.array(z.string()),
  /** The event id catching up resumes after. */
  cursor: z.string().optional(),
});

export type MailLedger = {
  /**
   * Takes a message for one turn: false when it was handled, or a turn
   * for it is already running.
   */
  readonly claim: (messageId: string) => Promise<boolean>;
  /** Records a claimed message as handled. */
  readonly done: (messageId: string) => Promise<void>;
  /**
   * Gives a claimed message back unhandled: its turn left it in silence,
   * so the next catch-up takes it again.
   */
  readonly release: (messageId: string) => void;
  /** Whether a turn for it is running in this process. */
  readonly claimed: (messageId: string) => boolean;
  /**
   * The handled ids and the catch-up cursor, and whether the ledger was
   * ever written: a catch-up ran, or a message was handled.
   */
  readonly read: () => Promise<{
    readonly ids: ReadonlySet<string>;
    readonly cursor: string | undefined;
    readonly started: boolean;
  }>;
  /**
   * Moves the catch-up cursor; with none (Macro had nothing yet), it marks
   * the ledger started, so the next catch-up reads from the start.
   */
  readonly advance: (cursor: string | undefined) => Promise<void>;
};

/** The ledger, in one JSON file: the newest {@link handledKept} ids, and the cursor. */
export const mailLedger = ({
  file,
  disk,
}: {
  readonly file: string;
  readonly disk: Pick<Disk, 'read' | 'write'>;
}): MailLedger => {
  const running = new Set<string>();
  // One write at a time: turns end, and catch-ups advance, concurrently.
  let writing: Promise<void> = Promise.resolve();
  const update = (
    change: (stored: z.infer<typeof Stored>) => z.infer<typeof Stored>
  ): Promise<void> => {
    const next = writing.then(async () => {
      const stored = (await readJson(disk, file, Stored)) ?? { ids: [] };
      await writeJson(disk, file, change(stored));
    });
    writing = next.catch(() => undefined);
    return next;
  };
  const read: MailLedger['read'] = async () => {
    await writing;
    const stored = await readJson(disk, file, Stored);
    return {
      ids: new Set(stored?.ids ?? []),
      cursor: stored?.cursor,
      started: stored !== undefined,
    };
  };
  return {
    claim: async (messageId) => {
      if (running.has(messageId)) return false;
      running.add(messageId);
      if ((await read()).ids.has(messageId)) {
        running.delete(messageId);
        return false;
      }
      return true;
    },
    done: async (messageId) => {
      try {
        await update(({ ids, cursor }) => ({
          ids: [...ids.filter((id) => id !== messageId), messageId].slice(
            -handledKept
          ),
          cursor,
        }));
      } finally {
        running.delete(messageId);
      }
    },
    release: (messageId) => {
      running.delete(messageId);
    },
    claimed: (messageId) => running.has(messageId),
    read,
    advance: (cursor) => update(({ ids }) => ({ ids, cursor })),
  };
};

/**
 * The arrivals to wake for since the cursor, paged until a short page.
 * Each one not handled is returned, for the same claim live events go
 * through. The cursor moves past an arrival only once it and every one
 * before it are handled: one whose turn hasn't ended (or never ran, in a
 * process that stopped) is read again by the next catch-up, and its claim
 * keeps that to one turn.
 *
 * With no ledger yet (a first start, or one whose state was lost), what
 * Macro kept is up to a week of mail: likely handled already by a process
 * whose state is gone, and stale for a first wake. The cursor is set to its
 * end and none of it wakes the agent; it can still read it. The ledger is
 * written even when Macro kept nothing, so mail that arrives before the next
 * reopen is caught up, not taken for that old mail.
 */
export const catchUp = async ({
  arrivals,
  ledger,
}: {
  readonly arrivals: MailArrivals;
  readonly ledger: Pick<MailLedger, 'read' | 'advance' | 'claimed'>;
}): Promise<readonly Arrival[]> => {
  const { ids, cursor, started } = await ledger.read();
  const fresh = !started;
  const found: Arrival[] = [];
  let after = cursor;
  let handledUpTo = cursor;
  let waiting = false;
  for (;;) {
    const page = await arrivals(after);
    for (const { eventId, arrival } of page) {
      after = eventId;
      const handled = fresh || ids.has(arrival.messageId);
      if (!handled) {
        waiting = true;
        if (!ledger.claimed(arrival.messageId)) found.push(arrival);
      }
      if (handled && !waiting) handledUpTo = eventId;
    }
    if (page.length < arrivalsPage) break;
  }
  if (fresh || handledUpTo !== cursor) await ledger.advance(handledUpTo);
  return found;
};

/** How long reading a mail's links may take before its arrival goes on without them. */
export const readTimeoutMs = 15_000;

/**
 * Each arrival with the keys of the links in its mail, read once here, so
 * the wake it starts carries them for its guard. A read that fails gives
 * none: the run is still a mail run, held to the rest. High-risk mail wakes
 * nobody, so it isn't read.
 */
export async function* withLinks(
  arrivals: AsyncIterable<Arrival>,
  read: (messageId: string) => Promise<{
    readonly untrusted: { readonly subject: string; readonly text: string };
  }>,
  {
    timeoutMs = readTimeoutMs,
    failed = () => undefined,
  }: {
    /** A read that takes longer gives up, so one stuck read never holds up the mail after it. */
    readonly timeoutMs?: number;
    /** Told when a read failed or timed out: that run carries no link keys. */
    readonly failed?: (messageId: string, error: unknown) => void;
  } = {}
): AsyncGenerator<Arrival> {
  for await (const arrival of arrivals) {
    if (arrival.injectionRisk === 'high') {
      yield arrival;
      continue;
    }
    let links: readonly string[] = [];
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const { untrusted } = await Promise.race([
        read(arrival.messageId),
        new Promise<never>((_, reject) => {
          timer = setTimeout(
            () => reject(new Error('read timed out')),
            timeoutMs
          );
        }),
      ]);
      links = linkKeys(`${untrusted.subject}\n${untrusted.text}`);
    } catch (error) {
      // Unread, it is still a mail run, held to everything else.
      failed(arrival.messageId, error);
    } finally {
      clearTimeout(timer);
    }
    yield { ...arrival, links };
  }
}

/**
 * Every arrival, from the events and from the catch-up on each (re)open.
 * The same message may come twice (an event and a catch-up); the ledger's
 * `claim` is what makes it one turn. Catch-ups run one at a time.
 */
export const mailArrivals = ({
  events,
  arrivals,
  ledger,
  failed,
}: {
  readonly events: MailEvents;
  readonly arrivals: MailArrivals;
  readonly ledger: Pick<MailLedger, 'read' | 'advance' | 'claimed'>;
  /** Told when a catch-up fails; the next open tries again. */
  readonly failed: (error: unknown) => void;
}): AsyncIterable<Arrival> =>
  pushed<Arrival>(async (emit) => {
    let catching: Promise<void> = Promise.resolve();
    await events({
      arrived: emit,
      opened: () => {
        catching = catching
          .then(async () => {
            for (const arrival of await catchUp({ arrivals, ledger }))
              emit(arrival);
          })
          .catch(failed);
      },
    });
  });
