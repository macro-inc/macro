import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';

/** How long the identity check may take before notifications are shown unchecked. */
export const SOCKET_IDENTITY_TIMEOUT_MS = 5_000;

/**
 * How many sockets in a row may be found authenticated as another account
 * before the gate stops reconnecting. graphql-ws reconnects at once after a
 * connection it acknowledged, so credentials that keep naming the other
 * account would otherwise reconnect every few seconds for as long as the page
 * is open. Notifications stay dropped either way.
 */
export const SOCKET_IDENTITY_MAX_RECONNECTS = 3;

/** What became of a notification handed to the gate. */
export type SocketIdentityDelivery = 'delivered' | 'held' | 'dropped';

type Outcome = 'verified' | 'mismatch' | 'failed' | 'timed_out' | 'superseded';

type Checking = {
  kind: 'checking';
  held: (() => void)[];
  abort: AbortController;
  span: Span;
};

type State = { kind: 'open' } | Checking | { kind: 'mismatched' };

export type SocketIdentityGate = {
  /** A socket connected: hold notifications until its account is checked. */
  connected(): void;
  /** Run `deliver` now, once the socket's account is checked, or never. */
  deliver(deliver: () => void): SocketIdentityDelivery;
  /** The session ended: drop held notifications and stop checking. */
  dispose(): void;
};

/**
 * Checks, on every connect, that the Soup websocket is authenticated as the
 * signed-in account, and holds the notifications it delivers until then.
 *
 * The server sends a socket the notifications of the account it authenticated
 * the upgrade as. A socket that belongs to another account, such as the one
 * signed out before, would show that account's notifications on this device.
 * On a mismatch the gate drops what it held and everything until the next
 * connect, and terminates the socket so graphql-ws reconnects with the
 * current credentials. A check that fails or takes too long releases what it
 * held: a server hiccup must never silence notifications.
 */
export function createGraphqlSoupSocketIdentityGate({
  signedInUserId,
  queryViewer,
  terminate,
  timeoutMs = SOCKET_IDENTITY_TIMEOUT_MS,
}: {
  /**
   * The signed-in account's Macro user id, once the session knows it: a socket
   * can connect before the app has read who signed in.
   */
  signedInUserId: (signal: AbortSignal) => Promise<string>;
  /** The account the connected socket is authenticated as (`user { id }`). */
  queryViewer: (signal: AbortSignal) => Promise<string | undefined>;
  /** Close the socket so graphql-ws reconnects. */
  terminate: () => void;
  timeoutMs?: number;
}): SocketIdentityGate {
  let state: State = { kind: 'open' };
  let mismatches = 0;

  const run = (deliver: () => void) => {
    try {
      deliver();
    } catch (error) {
      Telemetry.error(error, { surface: 'graphql-notifications' });
    }
  };

  const finish = (check: Checking, outcome: Outcome) => {
    if (state !== check) return;
    check.abort.abort();
    check.span.setAttr('websocket.identity.outcome', outcome);
    check.span.setAttr('websocket.identity.held', check.held.length);
    if (outcome === 'mismatch') {
      state = { kind: 'mismatched' };
      mismatches += 1;
      const reconnect = mismatches <= SOCKET_IDENTITY_MAX_RECONNECTS;
      check.span.setAttr('websocket.identity.mismatches', mismatches);
      check.span.setAttr('websocket.identity.reconnect', reconnect);
      check.span.error(
        new Error('GraphQL websocket is authenticated as another account')
      );
      check.span.end();
      if (reconnect) terminate();
      return;
    }
    if (outcome === 'verified') mismatches = 0;
    state = { kind: 'open' };
    if (outcome !== 'verified' && outcome !== 'superseded') {
      check.span.error(
        new Error(`GraphQL websocket identity check ${outcome}`)
      );
    }
    check.span.end();
    check.held.forEach(run);
  };

  const runCheck = async (check: Checking) => {
    let viewer: string | undefined;
    let signedIn: string;
    try {
      [viewer, signedIn] = await Promise.all([
        queryViewer(check.abort.signal),
        signedInUserId(check.abort.signal),
      ]);
    } catch {
      finish(check, 'failed');
      return;
    }
    if (viewer === undefined) finish(check, 'failed');
    else finish(check, viewer === signedIn ? 'verified' : 'mismatch');
  };

  return {
    connected() {
      // The socket this check was for is gone without a verdict. Its held
      // notifications are released rather than kept for the new socket's
      // verdict, which says nothing about the socket they came from.
      if (state.kind === 'checking') finish(state, 'superseded');

      const check: Checking = {
        kind: 'checking',
        held: [],
        abort: new AbortController(),
        span: Telemetry.span('graphql.websocket.identity_check'),
      };
      state = check;
      const timer = setTimeout(() => finish(check, 'timed_out'), timeoutMs);
      check.abort.signal.addEventListener('abort', () => clearTimeout(timer));
      fireAndForget(runCheck(check), 'graphql-soup-socket-identity');
    },

    deliver(deliver) {
      return match(state)
        .with({ kind: 'open' }, (): SocketIdentityDelivery => {
          run(deliver);
          return 'delivered';
        })
        .with({ kind: 'checking' }, (check): SocketIdentityDelivery => {
          check.held.push(deliver);
          return 'held';
        })
        .with({ kind: 'mismatched' }, (): SocketIdentityDelivery => 'dropped')
        .exhaustive();
    },

    dispose() {
      if (state.kind === 'checking') {
        state.abort.abort();
        state.span.setAttr('websocket.identity.outcome', 'disposed');
        state.span.end();
      }
      state = { kind: 'open' };
    },
  };
}
