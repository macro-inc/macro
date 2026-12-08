import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';

/** How long the identity check may take before notifications are shown unchecked. */
export const SOCKET_IDENTITY_TIMEOUT_MS = 5_000;

/**
 * How many times in a row the gate reconnects a socket found authenticated as
 * another account, or left unanswered after that. graphql-ws reconnects at
 * once after a connection it acknowledged, so credentials that keep naming the
 * other account would otherwise reconnect every few seconds for as long as the
 * page is open. Notifications stay dropped either way, and a change of
 * signed-in account starts over.
 */
export const SOCKET_IDENTITY_MAX_RECONNECTS = 3;

/**
 * How many notifications one check holds. A login can hold the check for as
 * long as it takes, so past this the rest are dropped: they stay on the server,
 * but this device skips what they drive (banner, sound, the inbox's refetch)
 * until the inbox next refetches.
 */
export const SOCKET_IDENTITY_MAX_HELD = 50;

/** What became of a notification handed to the gate. */
export type SocketIdentityDelivery = 'delivered' | 'held' | 'dropped';

/** Where a delivery reports the errors of the listeners it runs. */
export type DeliverySpan = Pick<Span, 'error'>;

/**
 * Delivers one notification. A notification the gate held is delivered after
 * its own receive span has ended, so it is handed the identity check's span to
 * report on instead.
 */
export type HeldDelivery = (release?: DeliverySpan) => void;

type Outcome = 'verified' | 'mismatch' | 'failed' | 'timed_out';

type Checking = {
  kind: 'checking';
  /**
   * The signed-in account the check compares with, or undefined while it
   * waits for the session to report one.
   */
  account: string | undefined;
  /** Whether the check's timeout runs: not while a login hides the account. */
  timed: boolean;
  /**
   * The socket could not answer while a login hid the account: asked again
   * once the account is reported, instead of releasing what it held.
   */
  unanswered?: boolean;
  held: HeldDelivery[];
  /** Notifications dropped because `held` was full. */
  overflowed: number;
  abort: AbortController;
  span: Span;
  /** Settles once the account's stand-in is on the span, which then ends. */
  hashed?: Promise<void>;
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
  /**
   * The signed-in account changed, or became unknown while a login replaces
   * the session: check the open socket against it again.
   */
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
 * server hiccup must never silence notifications. It keeps dropping instead
 * once a socket was found to be another account's for the same signed-in
 * account, and a socket that closes or is replaced before its verdict drops
 * what it held, since nothing says whose it was.
 */
export function createGraphqlSoupSocketIdentityGate({
  signedInUserId,
  queryViewer,
  terminate,
  reportedAccount: initialAccount,
  replacing: initiallyReplacing = false,
  hashAccount,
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
  /** Whether a login is already replacing the session. */
  replacing?: boolean;
  /**
   * An opaque stand-in for the signed-in account, recorded on the check's
   * span: the Macro user id can contain an email address.
   */
  hashAccount?: (account: string) => Promise<string>;
  timeoutMs?: number;
}): SocketIdentityGate {
  let state: State = { kind: 'closed' };
  let socketOpen = false;
  /** Reconnects spent on this signed-in account: a new account starts over. */
  let mismatches = 0;
  /** The signed-in account last reported, so a repeated report changes nothing. */
  let reportedAccount = initialAccount;
  /**
   * Evidence, kept apart from the reconnect count: a socket was found to be
   * another account's while `account` was signed in, and none has been
   * verified since. A login that hides the account and then reports the same
   * one again leaves it in place.
   */
  let mismatchedFor: { account: string | undefined } | undefined;
  /**
   * A login is replacing the session, so the account is unknown on purpose:
   * the open socket may still be the previous account's, and its check waits
   * for the new account however long the login takes.
   */
  let replacing = initiallyReplacing;

  const run = (deliver: HeldDelivery, release?: DeliverySpan) => {
    try {
      deliver(release);
    } catch (error) {
      Telemetry.error(error, { surface: 'graphql-notifications' });
    }
  };

  const endAfterHash = async (check: Checking) => {
    await check.hashed;
    check.span.end();
  };

  /** End the check's span, after its account stand-in, without delaying the verdict. */
  const endSpan = (check: Checking) =>
    fireAndForget(endAfterHash(check), 'graphql-soup-socket-identity');

  const finish = (
    check: Checking,
    outcome: Outcome,
    account: string | undefined = undefined
  ) => {
    if (state !== check) return;
    check.abort.abort();
    check.span.setAttr('websocket.identity.outcome', outcome);
    check.span.setAttr('websocket.identity.held', check.held.length);
    check.span.setAttr('websocket.identity.overflowed', check.overflowed);
    if (outcome === 'mismatch') {
      state = { kind: 'mismatched' };
      mismatchedFor = { account: reportedAccount };
      mismatches += 1;
      const reconnect = mismatches <= SOCKET_IDENTITY_MAX_RECONNECTS;
      check.span.setAttr('websocket.identity.mismatches', mismatches);
      check.span.setAttr('websocket.identity.reconnect', reconnect);
      check.span.setAttr('websocket.identity.dropped', check.held.length);
      check.span.error(
        new Error('GraphQL websocket is authenticated as another account')
      );
      endSpan(check);
      if (reconnect) terminate();
      return;
    }
    if (outcome === 'failed' || outcome === 'timed_out') {
      check.span.error(
        new Error(`GraphQL websocket identity check ${outcome}`)
      );
      // A socket already found to be another account's for this signed-in
      // account is most likely that account's again: an unanswered check
      // keeps dropping rather than showing what it held, and reconnects to
      // try again, within the same limit.
      if (mismatchedFor && mismatchedFor.account === reportedAccount) {
        state = { kind: 'mismatched' };
        mismatches += 1;
        const reconnect = mismatches <= SOCKET_IDENTITY_MAX_RECONNECTS;
        check.span.setAttr('websocket.identity.mismatches', mismatches);
        check.span.setAttr('websocket.identity.reconnect', reconnect);
        check.span.setAttr('websocket.identity.dropped', check.held.length);
        endSpan(check);
        if (reconnect) terminate();
        return;
      }
    }
    if (outcome === 'verified') {
      mismatches = 0;
      mismatchedFor = undefined;
    }
    state = { kind: 'open', account };
    check.span.run(() => {
      for (const deliver of check.held) run(deliver, check.span);
    });
    endSpan(check);
  };

  const recordAccountHash = async (check: Checking, account: string) => {
    if (!hashAccount) return;
    try {
      check.span.setAttr('user.id_hash', await hashAccount(account));
    } catch {
      check.span.setAttr('user.id_hash_unavailable', true);
    }
  };

  const runCheck = async (check: Checking) => {
    let viewer: string | undefined;
    let signedIn: string;
    const askViewer = async () => {
      const answer = await queryViewer(check.abort.signal);
      // An answer naming no viewer is a failure, and during a login it gets
      // the same second try, rather than waiting for the account only to
      // release what it held.
      if (answer === undefined && state === check && !check.timed)
        throw new Error('No viewer during a login');
      return answer;
    };
    try {
      [viewer, signedIn] = await Promise.all([
        askViewer(),
        signedInUserId(check.abort.signal),
      ]);
    } catch {
      // During a login, a failure would release what a socket that may be
      // the previous account's held: wait for the account and ask again.
      if (state === check && !check.timed) {
        check.unanswered = true;
        // Nothing waits on this attempt any more, including for the account.
        check.abort.abort();
        return;
      }
      finish(check, 'failed');
      return;
    }
    // Replaced or abandoned meanwhile: its span has ended.
    if (state !== check) return;
    check.hashed = recordAccountHash(check, signedIn);
    if (viewer === undefined) finish(check, 'failed');
    else if (viewer === signedIn) finish(check, 'verified', signedIn);
    else finish(check, 'mismatch');
  };

  const startTimer = (check: Checking) => {
    check.timed = true;
    const timer = setTimeout(() => finish(check, 'timed_out'), timeoutMs);
    check.abort.signal.addEventListener('abort', () => clearTimeout(timer));
  };

  /** Check the open socket, holding `held` and what arrives until the verdict. */
  const startCheck = (held: HeldDelivery[]) => {
    const check: Checking = {
      kind: 'checking',
      account: reportedAccount,
      timed: false,
      held,
      overflowed: 0,
      abort: new AbortController(),
      // The runtime would tag the span with the email-bearing user id;
      // `user.id_hash` stands in for it.
      span: Telemetry.anonymousSpan('graphql.websocket.identity_check'),
    };
    state = check;
    if (!replacing) startTimer(check);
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
    check.span.setAttr('websocket.identity.overflowed', check.overflowed);
    endSpan(check);
  };

  return {
    connected() {
      if (state.kind === 'disposed') return;
      // The socket this check was for is gone without a verdict, so its held
      // notifications may be another account's. They are dropped: the new
      // socket's verdict says nothing about the socket they came from.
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
      // The session reports the same account again, for example after a
      // token refresh. That is not a new account: a socket that ran out of
      // reconnects stays as it is.
      if (state.kind === 'disposed' || account === reportedAccount) return;
      reportedAccount = account;
      // Only a report that takes an account away comes from a login: the
      // first one arrives as an account.
      replacing = account === undefined;
      // A new account gets its own reconnects, whether or not a socket is
      // open; a closed one is checked when the next socket connects.
      mismatches = 0;
      if (!socketOpen) return;
      if (state.kind === 'checking') {
        // A check that started before the account was known is waiting for
        // it and compares with this one: let it finish rather than ask the
        // socket again.
        if (
          state.account === undefined &&
          account !== undefined &&
          !state.unanswered
        ) {
          state.account = account;
          if (!state.timed) startTimer(state);
          return;
        }
        // The same socket is checked again, so what it already held waits
        // for the new verdict instead of being released.
        state.span.setAttr(
          'websocket.identity.outcome',
          state.unanswered ? 'unanswered' : 'account_changed'
        );
        state.span.setAttr('websocket.identity.held', state.held.length);
        state.span.setAttr('websocket.identity.overflowed', state.overflowed);
        state.abort.abort();
        endSpan(state);
        startCheck(state.held);
        return;
      }
      if (
        state.kind === 'open' &&
        state.account !== undefined &&
        state.account === account
      )
        return;
      // Verified as another account, released unchecked, or found to be
      // another account's: hold until the socket is checked against the new
      // account, or, while a login replaces the session, until one is known.
      startCheck([]);
    },

    deliver(deliver) {
      return (
        match(state)
          .with({ kind: 'open' }, (): SocketIdentityDelivery => {
            run(deliver);
            return 'delivered';
          })
          .with({ kind: 'checking' }, (check): SocketIdentityDelivery => {
            if (check.held.length >= SOCKET_IDENTITY_MAX_HELD) {
              check.overflowed += 1;
              return 'dropped';
            }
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
