import { Telemetry } from '@macro-inc/observability';
import { fromPromise } from 'neverthrow';

type Request<T> = { value: T };

/**
 * Sends one value at a time and always ends on the last one asked for, so a
 * slow earlier write can never land after a newer one. Values asked for while
 * a send runs collapse into the latest. A send answers false when it failed,
 * or throws; the value held is then unknown, so the next one is always sent.
 */
export function createLatestValueSender<T>(options: {
  send: (value: T) => Promise<boolean>;
  /** The value the server holds before anything is sent, when only this sender changes it. */
  initial?: T;
  /**
   * Whether `next` needs no send after `applied` landed. Leave it out when
   * others can change the value too, so a value asked for again is sent again.
   */
  same?: (applied: T, next: T) => boolean;
  /** Reported with a send that threw. */
  surface: string;
}) {
  const same = options.same ?? (() => false);
  let wanted: Request<T> | undefined;
  /** The request handled last, sent or not: nothing newer is waiting once it is `wanted`. */
  let handled: Request<T> | undefined;
  let applied: Request<T> | undefined =
    options.initial === undefined ? undefined : { value: options.initial };
  let draining = false;
  let idle = Promise.resolve(true);

  /** Whether the value asked for last is the one the server holds. */
  const isSettled = () =>
    !!applied &&
    !!handled &&
    (applied === handled || same(applied.value, handled.value));

  const drain = async () => {
    for (let next = wanted; next && next !== handled; next = wanted) {
      handled = next;
      if (applied && same(applied.value, next.value)) continue;
      const sent = await fromPromise(
        (async () => await options.send(next.value))(),
        (error) => error
      );
      if (sent.isErr())
        Telemetry.error(sent.error, { surface: options.surface });
      // A failed send may still have landed: the server's value is unknown.
      applied = sent.isOk() && sent.value ? next : undefined;
    }
    // Nothing newer was asked for since the last check, and no await follows.
    draining = false;
    return isSettled();
  };

  return {
    /**
     * Asks for `value`; resolves once this sender is idle again: true when it
     * landed or a newer value replaced it, false when it is still owed.
     */
    send: async (value: T): Promise<boolean> => {
      const request = { value };
      wanted = request;
      if (!draining) {
        draining = true;
        idle = drain();
      }
      const settled = await idle;
      return settled || wanted !== request;
    },
  };
}
