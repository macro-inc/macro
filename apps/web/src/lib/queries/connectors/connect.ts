import {
  type ConnectChannel,
  type ConnectResult,
  listenForConnectResult,
  openConnectChannel,
} from '@core/connectors/connect-channel';
import { fireAndForget } from '@core/util/fireAndForget';
import { reserveOauthPopup } from '@core/util/oauth-popup';
import { isTauri } from '@core/util/platform';
import { throwOnErr } from '@core/util/result';
import { openExternalUrl } from '@core/util/url';
import { type Span, Telemetry } from '@macro-inc/observability';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type {
  Connector,
  ConnectorStatus,
  ConnectSurface,
} from '@service-cognition/generated/schemas';
import { readConnectors } from './connectors';
import { connectorListKey } from './keys';

/**
 * `connected` once the connection exists (every reader's list already holds
 * it); `closed` when the user left the flow without finishing, or when the
 * flow went on in this same tab.
 */
export type ConnectOutcome = 'connected' | 'closed';

type ConnectArgs = {
  /** The connector key: `app/{slug}` from the catalog, or one the server gave. */
  key: string;
  /**
   * An account the viewer manages (an agent teammate's user id) to connect
   * it for; the viewer's own account without one. The viewer still signs in
   * to the vendor, with whichever vendor account they choose.
   */
  account?: string;
  /**
   * What the connection is for: `import` from an import entry point, which
   * connects the surface the app's importer reads (Notion connects its REST
   * API apart from its MCP tools). Without it, the app's default.
   */
  surface?: ConnectSurface;
};

/** What the connect does with the tab it reserved. */
type ConsentTab = Pick<Window, 'closed' | 'close'> & {
  location: { href: string };
};

/** The browser and platform pieces a connect uses; tests pass their own. */
export type ConnectDeps = {
  /** Open a tab inside the click; null in the native apps or when blocked. */
  reserveTab: () => ConsentTab | null;
  /** Whether this is a native app, whose pages open in the system browser. */
  native: () => boolean;
  openExternal: (url: string) => void;
  /** Same-tab navigation, for a page no tab could be reserved for. */
  navigate: (url: string) => void;
  /** Where the callback page's result arrives; none without BroadcastChannel. */
  channel: () => ConnectChannel | undefined;
};

const BROWSER: ConnectDeps = {
  reserveTab: reserveOauthPopup,
  native: isTauri,
  openExternal: openExternalUrl,
  navigate: (url) => window.location.assign(url),
  channel: openConnectChannel,
};

// Matches the server's pending-connection lifetime.
const CONNECT_TIMEOUT_MS = 10 * 60 * 1000;
/** How often the consent tab is checked for having closed. */
const TAB_CHECK_MS = 1000;
/**
 * How long a closed consent tab's result may take to arrive: the callback
 * page announces it, then closes.
 */
const CLOSED_GRACE_MS = 2000;

function currentUserId() {
  return queryClient.getQueryData<UserInfoData>(authKeys.userInfo.queryKey)?.id;
}

/** The cached status of `key`, before the flow starts; unknown when not loaded. */
function cachedStatus(args: ConnectArgs): ConnectorStatus | undefined {
  return queryClient
    .getQueryData<Connector[]>(connectorListKey(args.account))
    ?.find((connector) => connector.key === args.key)?.status;
}

/**
 * Connect an app, or sign in to a server added by URL: ask the server how,
 * then open the page it answers with (the connector service's hosted connect
 * page, or for GitHub's account link the app's own `/app/connect/github`).
 *
 * The hosted flow ends on the app's connector callback page, which confirms
 * the connection with the server and tells this tab over a BroadcastChannel.
 * The page opens in a tab reserved inside the click; in the native apps in
 * the system browser, whose callback page cannot reach the app, so a return
 * to the window reads the list again; with no tab (a blocked popup) this tab
 * goes to the page itself, and the callback page brings the user back to
 * Settings → Integrations.
 *
 * Rejects when the server refuses or the connection fails.
 */
export async function connectConnector(
  args: ConnectArgs,
  overrides: Partial<ConnectDeps> = {}
): Promise<ConnectOutcome> {
  const deps = { ...BROWSER, ...overrides };
  // Safari only allows a tab opened inside the click: reserve one now (none
  // in the native apps), and close it again unless the answer needs it.
  const popup = deps.reserveTab();
  return await Telemetry.span('connector.connect', async (span) => {
    // An app's slug is public catalog data; a server's key holds its URL.
    span.setAttr('connector.kind', args.key.split('/')[0] ?? '');
    if (args.key.startsWith('app/'))
      span.setAttr('connector.app_slug', args.key.slice('app/'.length));
    span.setAttr('connector.native', deps.native());
    span.setAttr('connector.managed', args.account !== undefined);
    if (args.surface) span.setAttr('connector.surface', args.surface);
    try {
      const userId = currentUserId();
      const before = cachedStatus(args);
      const step = await span.span(
        'connector.start',
        async () =>
          await throwOnErr(
            async () =>
              await cognitionApiServiceClient.startConnectorConnect({
                key: args.key,
                account: args.account,
                surface: args.surface,
              })
          )
      );
      if (currentUserId() !== userId) {
        popup?.close();
        return 'closed';
      }
      span.setAttr('connector.step', step.type);
      const outcome = await openAndWait(args, step.url, popup, {
        span,
        userId,
        before,
        deps,
      });
      span.setAttr('connector.outcome', outcome);
      return outcome;
    } catch (error) {
      popup?.close();
      // Do not copy third-party errors or consent URLs into telemetry.
      span.error('Connector connection failed');
      throw error;
    }
  });
}

type WaitContext = {
  span: Span;
  userId: string | undefined;
  before: ConnectorStatus | undefined;
  deps: ConnectDeps;
};

async function openAndWait(
  args: ConnectArgs,
  url: string,
  popup: ConsentTab | null,
  context: WaitContext
): Promise<ConnectOutcome> {
  const { span, deps } = context;
  if (popup) {
    // The user closed the reserved tab before the server answered.
    if (popup.closed) return 'closed';
    span.setAttr('connector.opened_in', 'tab');
    popup.location.href = url;
  } else if (deps.native()) {
    span.setAttr('connector.opened_in', 'system-browser');
    deps.openExternal(url);
  } else {
    // A blocked popup, or a browser that opens none: go there in this tab.
    // The callback page confirms and brings the user back to Integrations.
    span.setAttr('connector.opened_in', 'same-tab');
    deps.navigate(url);
    return 'closed';
  }
  return await span.span(
    'connector.consent',
    async (wait) => await waitForResult(args, popup, { ...context, span: wait })
  );
}

type Settled =
  | { kind: 'result'; result: ConnectResult }
  | { kind: 'listed' }
  | { kind: 'closed' };

/**
 * Wait for the callback page's result for this connector. Also ends when the
 * consent tab closes without one, when a return to the window finds the
 * connection made (the native apps' system browser cannot announce it), when
 * another user signs in, or at the server's session lifetime.
 */
async function waitForResult(
  args: ConnectArgs,
  tab: ConsentTab | null,
  context: WaitContext
): Promise<ConnectOutcome> {
  const { span, userId } = context;
  // Not Promise.withResolvers: newer than the browser floor.
  let resolve: (settled: Settled) => void = () => {};
  const promise = new Promise<Settled>((settle) => {
    resolve = settle;
  });
  const stopListening = listenForConnectResult(
    { key: args.key, account: args.account, traceparent: span.traceparent() },
    (result) => resolve({ kind: 'result', result }),
    context.deps.channel()
  );
  let checking = false;
  /** A fresh list read: settles when it shows the connection newly made. */
  const checkList = async (settleOtherwise: boolean) => {
    if (checking) return;
    checking = true;
    try {
      const connector = await freshConnector(args);
      if (connector?.status === 'connected' && context.before !== 'connected')
        resolve({ kind: 'listed' });
      else if (settleOtherwise) resolve({ kind: 'closed' });
    } catch {
      if (settleOtherwise) resolve({ kind: 'closed' });
    } finally {
      checking = false;
    }
  };
  const onFocus = () => fireAndForget(checkList(false), 'connector-connect');
  window.addEventListener('focus', onFocus);
  let closedAt: number | undefined;
  const deadline = Date.now() + CONNECT_TIMEOUT_MS;
  const ticker = setInterval(() => {
    if (currentUserId() !== userId || Date.now() >= deadline) {
      resolve({ kind: 'closed' });
      return;
    }
    if (!tab?.closed) return;
    closedAt ??= Date.now();
    if (Date.now() - closedAt >= CLOSED_GRACE_MS)
      fireAndForget(checkList(true), 'connector-connect');
  }, TAB_CHECK_MS);
  try {
    const settled = await promise;
    span.setAttr('connector.settled_by', settled.kind);
    if (currentUserId() !== userId) return 'closed';
    if (settled.kind === 'closed') return 'closed';
    // The fresh read already put it in every reader's list.
    if (settled.kind === 'listed') return 'connected';
    if (settled.result.traceparent)
      span.setAttr('connector.callback_trace', settled.result.traceparent);
    if (settled.result.outcome === 'failed')
      throw new Error('The connection could not be made');
    return await recordConnected(args);
  } finally {
    clearInterval(ticker);
    window.removeEventListener('focus', onFocus);
    stopListening();
  }
}

/** The connector as the server lists it now, if the user holds it. */
async function freshConnector(
  args: ConnectArgs
): Promise<Connector | undefined> {
  const list = await readConnectors(args.account);
  return list.find((connector) => connector.key === args.key);
}

/** After the callback page confirmed: read the connection the server made. */
async function recordConnected(args: ConnectArgs): Promise<ConnectOutcome> {
  const connector = await freshConnector(args);
  if (connector?.status !== 'connected')
    throw new Error('The connection was recorded but is not usable');
  return 'connected';
}
