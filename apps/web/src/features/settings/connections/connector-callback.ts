import type { ConnectorCallback } from '@core/connectors/callback-params';
import type {
  ConnectResult,
  ConnectResultOutcome,
} from '@core/connectors/connect-channel';
import { Telemetry } from '@macro-inc/observability';

/** What the callback page does once it knows who is signed in. */
export type CallbackPhase =
  /** Nobody is signed in: the callback is held, the user signs in, then back. */
  | { kind: 'sign-in' }
  /** The callback was confirmed or refused. */
  | {
      kind: 'done';
      outcome: ConnectResultOutcome;
      /** The tab that began the connect took the result: this one may close. */
      handedBack: boolean;
    };

export type CallbackDeps = {
  /** The connector the page's path names; undefined when it names none. */
  target: { key: string; account?: string } | undefined;
  /** Whether a user is signed in in this browser, once known. */
  signedIn: boolean;
  /** The values the address bar carried, taken once at startup. */
  takeCaptured: () => ConnectorCallback | undefined;
  /** A callback held across a sign-in for this target, taken once. */
  takeHeld: (target: {
    key: string;
    account?: string;
  }) => ConnectorCallback | undefined;
  /** Hold the callback across a sign-in; false when it can't be kept. */
  holdForSignIn: (callback: ConnectorCallback) => boolean;
  /** Ask the server to record it; only ever called while signed in. */
  confirm: (callback: ConnectorCallback) => Promise<ConnectResultOutcome>;
  /** Tell the tab that began the connect; resolves with its answer, if any. */
  announce: (
    result: Omit<ConnectResult, 'type' | 'id'>
  ) => Promise<{ traceparent?: string } | undefined>;
};

/**
 * Finish a hosted connect flow on Macro's callback page. Nothing is posted
 * unless a user is signed in: signed out, the callback is held for this tab
 * and the page sends the user to sign in, then confirms on the way back. The
 * server completes the flow only for the user who began it, so another
 * signed-in user sees it fail. A callback is used once.
 */
export async function finishConnectorCallback(
  deps: CallbackDeps
): Promise<CallbackPhase> {
  return await Telemetry.span('connector.callback', async (span) => {
    const target = deps.target;
    if (target) {
      // An app's slug is public catalog data; a server's key holds its URL.
      span.setAttr('connector.kind', target.key.split('/')[0] ?? '');
      if (target.key.startsWith('app/'))
        span.setAttr('connector.app_slug', target.key.slice('app/'.length));
      span.setAttr('connector.managed', target.account !== undefined);
    }
    const fromAddress = deps.takeCaptured();
    const callback =
      fromAddress ?? (target ? deps.takeHeld(target) : undefined);
    span.setAttr('connector.callback_source', fromAddress ? 'url' : 'held');
    if (!callback) {
      span.setAttr('connector.outcome', 'missing');
      return { kind: 'done', outcome: 'failed', handedBack: false };
    }
    if (!deps.signedIn) {
      const held = deps.holdForSignIn(callback);
      span.setAttr('connector.outcome', held ? 'sign-in' : 'unheld');
      if (held) return { kind: 'sign-in' };
      return { kind: 'done', outcome: 'failed', handedBack: false };
    }
    const outcome = await span.span(
      'connector.complete',
      async () => await deps.confirm(callback)
    );
    span.setAttr('connector.outcome', outcome);
    const ack = await deps.announce({
      key: callback.key,
      account: callback.account,
      outcome,
      traceparent: span.traceparent(),
    });
    span.setAttr('connector.handed_back', ack !== undefined);
    if (ack?.traceparent)
      span.setAttr('connector.connect_trace', ack.traceparent);
    return { kind: 'done', outcome, handedBack: ack !== undefined };
  });
}
