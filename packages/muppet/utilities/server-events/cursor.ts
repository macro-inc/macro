/**
 * Where a server event log's reader stands, as a pure reducer: events pulled
 * and not yet handled, the last one handled (the durable cursor), and how far
 * the server has been told. `serverEvents` is its shell.
 */

/** What every event of a server's per-agent log carries besides its kind and payload. */
export type ServerEvent = {
  /** What a redelivered event is told apart by. */
  readonly id: string;
  /** Its place in the log: increases, with holes. */
  readonly seq: number;
  /** When it was produced, ISO 8601. */
  readonly occurredAt: string;
  /** The producer's W3C trace context. */
  readonly traceparent?: string | null;
};

/** The last event every handler finished: what is written to disk, and what an ack names. */
export type Receipt = Pick<ServerEvent, 'seq' | 'id' | 'occurredAt'>;

export type CursorState<Event extends ServerEvent> = {
  /** The last event handled; the next read starts after it. */
  readonly cursor: Receipt | undefined;
  /** Pulled and not yet handled, oldest first. The first is the one being handled. */
  readonly inFlight: readonly Event[];
  /** The highest seq the server confirmed. Unknown until an ack in this process answers. */
  readonly acked: number | undefined;
  /** The seq of the ack waiting for its answer: at most one at a time. */
  readonly acking: number | undefined;
};

export type CursorInput<Event extends ServerEvent> =
  /** A read answered these events. */
  | { readonly kind: 'pulled'; readonly events: readonly Event[] }
  /** Every handler finished the event with this id. */
  | { readonly kind: 'settled'; readonly id: string }
  /** The server confirmed an ack up to this seq. */
  | { readonly kind: 'acked'; readonly seq: number }
  /** The ack waiting for its answer failed; a later step sends it again. */
  | { readonly kind: 'ackFailed' };

export type CursorEffect<Event extends ServerEvent> =
  /** Hand these to the handlers, in order. */
  | { readonly kind: 'deliver'; readonly events: readonly Event[] }
  /** Write the receipt to disk, before any effect after it. */
  | { readonly kind: 'writeCursor'; readonly receipt: Receipt }
  /** Tell the server everything up to the receipt is handled. */
  | { readonly kind: 'ack'; readonly receipt: Receipt };

export type Stepped<Event extends ServerEvent> = {
  readonly state: CursorState<Event>;
  readonly effects: readonly CursorEffect<Event>[];
};

/** A reader that has handled up to `cursor`, from disk, and pulled nothing yet. */
export const startAt = <Event extends ServerEvent>(
  cursor: Receipt | undefined
): CursorState<Event> => ({
  cursor,
  inFlight: [],
  acked: undefined,
  acking: undefined,
});

/** Where the next read starts: after the last event handled, or, on a first run, after the server's ack. */
export const readAfter = <Event extends ServerEvent>(
  state: CursorState<Event>
): number | undefined => state.inFlight.at(-1)?.seq ?? state.cursor?.seq;

/** An ack for the cursor, when it is ahead of what the server confirmed and none is waiting. */
const ackDue = <Event extends ServerEvent>(
  state: CursorState<Event>
): Stepped<Event> => {
  const { cursor, acked, acking } = state;
  if (
    cursor === undefined ||
    acking !== undefined ||
    (acked !== undefined && cursor.seq <= acked)
  )
    return { state, effects: [] };
  return {
    state: { ...state, acking: cursor.seq },
    effects: [{ kind: 'ack', receipt: cursor }],
  };
};

const receiptOf = ({ seq, id, occurredAt }: ServerEvent): Receipt => ({
  seq,
  id,
  occurredAt,
});

/**
 * One step. A pulled event at or before the last one known is dropped, so a
 * read that overlaps the last never delivers twice. Events settle in the
 * order they were delivered: settling any other throws. The cursor is
 * written before the ack that names it. Acks are one at a time; while one
 * waits, later receipts wait, and the ack after it names the newest. A
 * failed ack is sent again at the next pull or settle.
 */
export const step = <Event extends ServerEvent>(
  state: CursorState<Event>,
  input: CursorInput<Event>
): Stepped<Event> => {
  if (input.kind === 'pulled') {
    const last = readAfter(state);
    const fresh = [...input.events]
      .filter(({ seq }) => last === undefined || seq > last)
      .sort((left, right) => left.seq - right.seq);
    const acking = ackDue({
      ...state,
      inFlight: [...state.inFlight, ...fresh],
    });
    return {
      state: acking.state,
      effects: [
        ...acking.effects,
        ...(fresh.length === 0
          ? []
          : [{ kind: 'deliver' as const, events: fresh }]),
      ],
    };
  }
  if (input.kind === 'settled') {
    const [head, ...rest] = state.inFlight;
    if (head === undefined || head.id !== input.id)
      throw new Error(
        `event ${input.id} settled out of order: ${head === undefined ? 'nothing' : head.id} was being handled`
      );
    const receipt = receiptOf(head);
    const acking = ackDue({ ...state, cursor: receipt, inFlight: rest });
    return {
      state: acking.state,
      effects: [{ kind: 'writeCursor', receipt }, ...acking.effects],
    };
  }
  if (input.kind === 'acked')
    return ackDue({
      ...state,
      acked: Math.max(state.acked ?? input.seq, input.seq),
      acking: undefined,
    });
  if (input.kind === 'ackFailed')
    return { state: { ...state, acking: undefined }, effects: [] };
  return input satisfies never;
};
