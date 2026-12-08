import {
  assignOauthUrl,
  reserveOauthPopup,
} from '@core/connectors/oauth-popup';
import { isTauri } from '@core/util/platform';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type {
  Connector,
  ConnectStep,
} from '@service-cognition/generated/schemas';
import { Result } from 'neverthrow';
import { invalidateConnectors, upsertConnector } from './connectors';

/**
 * `connected` once the connection exists (every reader's list already holds
 * it); `closed` when the user left the flow without finishing.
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
};

/** How often a connect page that cannot report back is checked on. */
const COMPLETE_POLL_MS = 2000;
// Matches the server's pending-connection lifetime.
const COMPLETE_TIMEOUT_MS = 10 * 60 * 1000;
/** Polls left once the tab has closed, if the one that would see it failed. */
const CLOSED_RETRIES = 3;

function currentUserId() {
  return queryClient.getQueryData<UserInfoData>(authKeys.userInfo.queryKey)?.id;
}

/** A catalog app's key, as opposed to a server added by URL. */
const isAppKey = (key: string) => key.startsWith('app/');

const sleep = (ms: number) =>
  new Promise<void>((resolve) => setTimeout(resolve, ms));

/**
 * Connect an app, or sign in to a server added by URL: ask the server how,
 * do what it answers, then have it record the connection.
 *
 * The server answers with a consent page to open in a popup on the web or
 * the system browser in native apps. Completion is polled until the server
 * records the connection. GitHub account linking uses the same flow with
 * the app's own `/app/connect/github` page.
 *
 * Rejects when the server refuses or the connection fails.
 */
export async function connectConnector(
  args: ConnectArgs
): Promise<ConnectOutcome> {
  // The server may answer with a page to open, which Safari only allows from
  // a tab opened inside the click: reserve one now (none in the native apps),
  // and close it again unless the answer needs it. An app's page (Connect's
  // consent, the vendor it sends to, the app's own GitHub link page) keeps
  // the link to this tab, so `finishTab` can still close it from another
  // origin; a server added by URL picks its own authorization page, which
  // must not be able to navigate Macro.
  const popup = reserveOauthPopup({ keepOpener: isAppKey(args.key) });
  return await Telemetry.span('connector.connect', async (span) => {
    // An app's slug is public catalog data; a server's key holds its URL.
    span.setAttr('connector.kind', args.key.split('/')[0] ?? '');
    if (isAppKey(args.key))
      span.setAttr('connector.app_slug', args.key.slice('app/'.length));
    span.setAttr('connector.native', isTauri());
    span.setAttr('connector.managed', args.account !== undefined);
    try {
      const userId = currentUserId();
      const step = await span.span(
        'connector.start',
        async () =>
          await throwOnErr(
            async () =>
              await cognitionApiServiceClient.startConnectorConnect({
                key: args.key,
                account: args.account,
              })
          )
      );
      if (currentUserId() !== userId) {
        finishTab(popup, span);
        return 'closed';
      }
      const outcome = await followStep(args, step, popup, span, userId);
      span.setAttr('connector.outcome', outcome);
      return outcome;
    } catch (error) {
      finishTab(popup, span);
      // Do not copy third-party errors or consent URLs into telemetry.
      span.error('Connector connection failed');
      throw error;
    }
  });
}

async function followStep(
  args: ConnectArgs,
  step: ConnectStep,
  popup: Window | null,
  span: Span,
  userId: string | undefined
): Promise<ConnectOutcome> {
  if (step.type !== 'openUrl')
    throw new Error('The server answered with an unknown connect step');
  span.setAttr('connector.step', 'openUrl');
  // Without a reserved tab (native apps, or a blocked popup), open externally.
  assignOauthUrl(popup, step.url);
  return await span.span(
    'connector.consent',
    async () => await pollCompletion(args, popup, userId, span)
  );
}

/**
 * Ask the server to record the connection until it exists, the consent tab
 * is closed, the session expires, or another user signs in. Setup can take
 * minutes and hundreds of polls, so a failed poll doesn't end it; only the
 * last answer counts. When it ends, `finishTab` retires the tab.
 */
async function pollCompletion(
  args: ConnectArgs,
  tab: Window | null,
  userId: string | undefined,
  span: Span
): Promise<ConnectOutcome> {
  const deadline = Date.now() + COMPLETE_TIMEOUT_MS;
  let closedRetries = CLOSED_RETRIES;
  let failure: ConstructorParameters<typeof ThrownResultError>[0] | undefined;
  while (Date.now() < deadline && currentUserId() === userId) {
    const closed = tab?.closed ?? false;
    const result = await cognitionApiServiceClient.completeConnectorConnect({
      key: args.key,
      account: args.account,
    });
    if (result.isOk()) {
      finishTab(tab, span);
      if (currentUserId() !== userId) return 'closed';
      return await recordConnected(result.value, args.account);
    }
    failure = result.error.some((error) => error.code === 'NOT_FOUND')
      ? undefined
      : result.error;
    if (closed && (!failure || closedRetries-- <= 0)) break;
    await sleep(COMPLETE_POLL_MS);
  }
  finishTab(tab, span);
  if (failure && currentUserId() === userId)
    throw new ThrownResultError(failure);
  return 'closed';
}

/** Close the consent tab once polling finishes, if the browser allows it. */
function finishTab(tab: Window | null, span: Span) {
  if (!tab || tab.closed) return;
  const retired = closeTab(tab);
  span.setAttr('connector.tab_retired', retired.isOk());
}

const closeTab = Result.fromThrowable(
  (tab: Window) => tab.close(),
  () => ({ kind: 'close-refused' as const })
);

async function recordConnected(
  connector: Connector,
  account: string | undefined
): Promise<ConnectOutcome> {
  upsertConnector(connector, account);
  await invalidateConnectors(account);
  if (connector.status !== 'connected')
    throw new Error('The connection was recorded but is not usable');
  return 'connected';
}

/** What the connector's redirect carried, as the callback page took it. */
export type ConnectorRedirect = {
  state: string;
  code?: string;
  iss?: string;
  error?: string;
};

/**
 * Finish a connect with the redirect the connector service sent the browser
 * back with, and record the connection it made. Answers whether it is
 * usable; the app's tab that started the connect sees it on its next poll.
 */
export async function finishConnectorCallback(
  redirect: ConnectorRedirect
): Promise<{ connected: boolean; key?: string }> {
  const result =
    await cognitionApiServiceClient.finishConnectorCallback(redirect);
  if (result.isErr()) return { connected: false };
  upsertConnector(result.value, undefined);
  await invalidateConnectors(undefined);
  return {
    connected: result.value.status === 'connected',
    key: result.value.key,
  };
}
