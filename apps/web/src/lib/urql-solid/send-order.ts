import type { Operation, OperationContext } from '@urql/core';

/**
 * The order in which this page's query observers send their requests. Each
 * send puts the next number in its operation context, which urql keeps on
 * the operation of every result that send produces, so a reader can tell
 * an answer to a request it sent after some moment from one to a request
 * already out then, or one another reader of the same key sent earlier:
 * urql hands every result of a key to all of its readers. The order spans
 * every observer because those readers are different observers.
 *
 * An operation an exchange sends again keeps its number: it reads as sent
 * when it was first sent.
 */
const SEND_ORDER_CONTEXT_KEY = '__macroSendOrder';

let lastSent = 0;

/** Gives a send the next number, in its context; returns the number. */
export function stampSend(context: Partial<OperationContext>): number {
  lastSent += 1;
  context[SEND_ORDER_CONTEXT_KEY] = lastSent;
  return lastSent;
}

/** The number of the latest send so far: every later send's is greater. */
export function lastSendOrder(): number {
  return lastSent;
}

/** The number of the send that produced a result, if an observer sent it. */
export function sendOrderOf(operation: Operation): number | undefined {
  const order: unknown = operation.context[SEND_ORDER_CONTEXT_KEY];
  return typeof order === 'number' ? order : undefined;
}
