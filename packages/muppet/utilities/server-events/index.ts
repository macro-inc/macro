/**
 * A server's per-agent event log as a source: long-polls it by cursor,
 * hands each event to the handlers in log order, and once every handler
 * has finished one, writes its receipt to disk and acks it to the server.
 *
 * Delivery is at least once. After a crash, a runtime update or a restart
 * the source resumes from the receipt on disk, so the event that was being
 * handled is delivered again: handlers dedupe by the event's `id`. The
 * source is `replayable`: an update's fence holds events it has pulled, and
 * the next runtime pulls them again. Acks may lag the receipt; the receipt
 * on disk is what the next read starts from.
 *
 *     const events = serverEvents({
 *       list: (after, waitSeconds) => macro.me.teammateEvents({ after, waitSeconds }),
 *       ack: ({ seq }) => macro.me.ackTeammateEvents(seq),
 *       cursor: fileCursor({ files, file }),
 *       clock,
 *       onError,
 *     });
 */
import { z } from 'zod';
import { type Source, source } from '../../core/event.ts';
import type { Files } from '../../core/state.ts';
import { describeEvent } from '../../internal/event-envelope.ts';
import { acknowledgeMaintenanceEvent } from '../../internal/schedule-acknowledgement.ts';
import type { Clock } from '../time/index.ts';
import {
  type CursorInput,
  type Receipt,
  readAfter,
  type ServerEvent,
  startAt,
  step,
} from './cursor.ts';

export {
  type CursorEffect,
  type CursorInput,
  type CursorState,
  type Receipt,
  readAfter,
  type ServerEvent,
  type Stepped,
  startAt,
  step,
} from './cursor.ts';

/** Where the last handled event's receipt is kept. */
export type ReceiptStore = {
  readonly read: () => Promise<Receipt | undefined>;
  readonly write: (receipt: Receipt) => Promise<void>;
};

const ReceiptFile = z.object({
  seq: z.number().int(),
  id: z.string(),
  occurredAt: z.string(),
});

/**
 * The receipt as a JSON file. Keep it out of version control: rolling the
 * agent's repository back must not replay events already handled.
 */
export const fileCursor = ({
  files,
  file,
}: {
  readonly files: Files;
  readonly file: string;
}): ReceiptStore => ({
  read: async () => {
    const text = await files.read(file);
    return text === undefined ? undefined : ReceiptFile.parse(JSON.parse(text));
  },
  write: (receipt) => files.write(file, JSON.stringify(receipt)),
});

/** The longest a read waits for an event; the server caps it here too. */
export const longestWaitSeconds = 30;

/** How long to wait before trying again after `failures` failures in a row: 1 s, doubling, at most 60 s. */
export const retryDelayMs = (failures: number): number =>
  Math.min(1_000 * 2 ** Math.max(failures - 1, 0), 60_000);

/** What failed: a read of the log, an ack, or reading or writing the receipt. */
export type ServerEventsFailure = {
  readonly phase: 'list' | 'ack' | 'cursor';
  readonly error: unknown;
};

/**
 * The source. A failed read is tried again after `retryDelayMs`, a failed
 * receipt write the same way (the next event waits for it), and a failed ack
 * at the next read or receipt. A receipt that can't be read starts from the
 * server's ack, which is never ahead of it.
 */
export const serverEvents = <Event extends ServerEvent>({
  list,
  ack,
  cursor,
  clock,
  onError,
  waitSeconds = longestWaitSeconds,
}: {
  /**
   * The events after `after`, or after the server's ack when it is
   * undefined, oldest first. With none, waits up to `waitSeconds` for one.
   */
  readonly list: (
    after: number | undefined,
    waitSeconds: number
  ) => Promise<readonly Event[]>;
  /** Tells the server every event up to the receipt is handled. */
  readonly ack: (receipt: Receipt) => Promise<void>;
  readonly cursor: ReceiptStore;
  readonly clock: Pick<Clock, 'sleep'>;
  /** Told every failure; the source carries on. */
  readonly onError: (failure: ServerEventsFailure) => void;
  readonly waitSeconds?: number;
}): Source<Event> => {
  async function* events(): AsyncGenerator<Event> {
    const stored = await cursor.read().catch((error: unknown) => {
      onError({ phase: 'cursor', error });
      return undefined;
    });
    let state = startAt<Event>(stored);

    const writeReceipt = async (receipt: Receipt): Promise<void> => {
      for (let failures = 1; ; failures += 1) {
        try {
          await cursor.write(receipt);
          return;
        } catch (error) {
          onError({ phase: 'cursor', error });
          await clock.sleep(retryDelayMs(failures));
        }
      }
    };

    // Not awaited: the next event doesn't wait on the server.
    const sendAck = async (receipt: Receipt): Promise<void> => {
      try {
        await ack(receipt);
      } catch (error) {
        onError({ phase: 'ack', error });
        await apply({ kind: 'ackFailed' });
        return;
      }
      await apply({ kind: 'acked', seq: receipt.seq });
    };

    /** Steps, then carries out the effects in order; returns the events to deliver. */
    const apply = async (input: CursorInput<Event>): Promise<Event[]> => {
      const stepped = step(state, input);
      state = stepped.state;
      const deliver: Event[] = [];
      for (const effect of stepped.effects) {
        if (effect.kind === 'deliver') deliver.push(...effect.events);
        else if (effect.kind === 'writeCursor')
          await writeReceipt(effect.receipt);
        else void sendAck(effect.receipt);
      }
      return deliver;
    };

    for (let failures = 0; ; ) {
      let page: readonly Event[];
      try {
        page = await list(readAfter(state), waitSeconds);
        failures = 0;
      } catch (error) {
        failures += 1;
        onError({ phase: 'list', error });
        await clock.sleep(retryDelayMs(failures));
        continue;
      }
      for (const event of await apply({ kind: 'pulled', events: page })) {
        describeEvent(event, {
          id: event.id,
          occurredAt: event.occurredAt,
          ...(event.traceparent == null
            ? {}
            : { traceparent: event.traceparent }),
        });
        // An update's drain waits until the receipt is on disk.
        const acknowledged = acknowledgeMaintenanceEvent(event);
        yield event;
        await apply({ kind: 'settled', id: event.id });
        acknowledged();
      }
    }
  }
  return source(events(), 'replayable');
};
