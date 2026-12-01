import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';

/** How long the identity check may take before notifications are shown unchecked. */
export const SOCKET_IDENTITY_TIMEOUT_MS = 5_000;

/**
 * How many times in a row the gate reconnects a socket found authenticated as
 * another account. graphql-ws reconnects at once after a connection it
 * acknowledged, so credentials that keep naming the other account would
 * otherwise reconnect every few seconds for as long as the page is open.
 * Notifications stay dropped either way, and a change of signed-in account
 * starts over.
 */
export const SOCKET_IDENTITY_MAX_RECONNECTS = 3;

/** What became of a notification handed to the gate. */
export type SocketIdentityDelivery = 'delivered' | 'held' | 'dropped';

/**
 * Delivers one notification. A notification the gate held is delivered later,
 * inside the identity check's span, after its own receive span has ended.
 */
export type HeldDelivery = () => void;

type Outcome = 'verified' | 'mismatch' | 'failed' | 'timed_out';

type Checking = {
  kind: 'checking';
  held: HeldDelivery[];
  abort: AbortController;
  span: Span;
};

type State =
  /** Delivering: the socket is verified as `account`, or could not be checked. */
  | { kind: 'open'; account: string | undefined }
  | Checking
  | { kind: 'mismatched' }
  /** No socket: the next one to connect is checked before it delivers. */
  | { kind: 'closed' }
  /** The session ended; nothing is checked or delivered again. */
  | { kind: 'disposed' };

export type SocketIdentityGate = {
  /** A socket connected: hold notifications until its account is checked. */
  connected(): void;
  /** The socket closed: drop what it held; the next connect is checked. */
  closed(): void;
  /** The signed-in account changed: check the open socket against it again. */
  accountChanged(account: string | undefined): void;
  /** Deliver now, once the socket's account is checked, or never. */
  deliver(deliver: HeldDelivery): SocketIdentityDelivery;
  /** The session ended: drop held notifications and stop checking for good. */
  dispose(): void;
};

/**
 * Checks that the Soup websocket is authenticated as the signed-in account,
 * and holds the notifications it delivers until then: on every connect, and
 * again whenever the signed-in account changes under an open socket.
 *
 * The server sends a socket the notifications of the account it authenticated
 * the upgrade as. A socket that belongs to another account, such as the one
 * signed out before, would show that account's notifications on this device.
 * On a mismatch the gate drops what it held and everything until the next
 * check, and terminates the socket so graphql-ws reconnects with the current
 * credentials. A check that fails or takes too long releases what it held: a
 * server hiccup must never silence notifications. A socket that closes or is
 * replaced before its verdict drops what it held, since nothing says whose it
 * was.
 */
export function createGraphqlSoupSocketIdentityGate({
  signedInUserId,
  queryViewer,
  terminate,
  reportedAccount: initialAccount,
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
  /** The signed-in account the session already reported, if any. */
  reportedAccount?: string;
  timeoutMs?: number;
}): SocketIdentityGate {
  let state: State = { kind: 'open', account: undefined };
  let socketOpen = false;
  let mismatches = 0;
  /** The signed-in account last reported, so a repeated report changes nothing. */
  let reportedAccount = initialAccount;

  const run = (deliver: HeldDelivery) => {
    try {
      deliver();
    } catch (error) {
      Telemetry.error(error, { surface: 'graphql-notifications' });
    }
  };

  const finish = (
    check: Checking,
    outcome: Outcome,
    account: string | undefined = undefined
  ) => {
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
    state = { kind: 'open', account };
    if (outcome === 'failed' || outcome === 'timed_out') {
      check.span.error(
        new Error(`GraphQL websocket identity check ${outcome}`)
      );
    }
    check.span.run(() => {
      for (const deliver of check.held) run(deliver);
    });
    check.span.end();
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
    else if (viewer === signedIn) finish(check, 'verified', signedIn);
    else finish(check, 'mismatch');
  };

  /** Check the open socket, holding `held` and what arrives until the verdict. */
  const startCheck = (held: HeldDelivery[]) => {
    const check: Checking = {
      kind: 'checking',
      held,
      abort: new AbortController(),
      span: Telemetry.span('graphql.websocket.identity_check'),
    };
    state = check;
    const timer = setTimeout(() => finish(check, 'timed_out'), timeoutMs);
    check.abort.signal.addEventListener('abort', () => clearTimeout(timer));
    fireAndForget(runCheck(check), 'graphql-soup-socket-identity');
  };

  /** End a check without a verdict, dropping what it held. */
  const abandon = (
    check: Checking,
    outcome: 'superseded' | 'closed' | 'disposed'
  ) => {
    check.abort.abort();
    check.span.setAttr('websocket.identity.outcome', outcome);
    check.span.setAttr('websocket.identity.dropped', check.held.length);
    check.span.end();
  };

  return {
    connected() {
      if (state.kind === 'disposed') return;
      // The socket this check was for is gone without a verdict, so its held
      // notifications may be another account's. They are dropped: the new
      // socket's verdict says nothing about the socket they came from, and
      // they stay in the inbox; only their banner is lost.
      if (state.kind === 'checking') abandon(state, 'superseded');
      socketOpen = true;
      startCheck([]);
    },

    closed() {
      if (state.kind === 'disposed') return;
      socketOpen = false;
      // Like a replaced socket, a closed one has no verdict to give, and its
      // check would otherwise time out or fail and show what it held.
      if (state.kind === 'checking') abandon(state, 'closed');
      state = { kind: 'closed' };
    },

    accountChanged(account) {
      if (state.kind === 'disposed' || account === undefined) return;
      // The session reports the same account again, for example after a
      // token refresh. That is not a new account: a socket that ran out of
      // reconnects stays as it is.
      const repeated = account === reportedAccount;
      reportedAccount = account;
      if (repeated) return;
      if (state.kind === 'open' && state.account === account) return;
      // A new account gets its own reconnects, whether or not a socket is
      // open; a closed one is checked when the next socket connects.
      mismatches = 0;
      if (!socketOpen) return;
      // The same socket is checked again, so what it already held waits for
      // the new verdict instead of being released.
      let held: HeldDelivery[] = [];
      if (state.kind === 'checking') {
        held = state.held;
        state.span.setAttr('websocket.identity.outcome', 'account_changed');
        state.abort.abort();
        state.span.end();
      }
      startCheck(held);
    },

    deliver(deliver) {
      return (
        match(state)
          .with({ kind: 'open' }, (): SocketIdentityDelivery => {
            run(deliver);
            return 'delivered';
          })
          .with({ kind: 'checking' }, (check): SocketIdentityDelivery => {
            check.held.push(deliver);
            return 'held';
          })
          .with({ kind: 'mismatched' }, (): SocketIdentityDelivery => 'dropped')
          .with({ kind: 'closed' }, (): SocketIdentityDelivery => 'dropped')
          .with({ kind: 'disposed' }, (): SocketIdentityDelivery => 'dropped')
          // A state this gate does not know: deliver rather than silence.
          .exhaustive((): SocketIdentityDelivery => {
            run(deliver);
            return 'delivered';
          })
      );
    },

    dispose() {
      if (state.kind === 'checking') abandon(state, 'disposed');
      state = { kind: 'disposed' };
    },
  };
}
