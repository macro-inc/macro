import { integrationKey } from '@core/connectors/integration-id';
import { SERVER_HOSTS } from '@core/constant/servers';
import { openNangoConnectUI } from '@core/nango/connect-ui';
import { openPipedreamConnectUI } from '@core/pipedream/connect-ui';
import { assignOauthUrl, reserveOauthPopup } from '@core/pipedream/oauth-popup';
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
import { match } from 'ts-pattern';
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
  /**
   * Where an embedded connect dialog mounts. By default inside the open
   * modal the connect started from (see `defaultContainer`), else
   * `document.body`. A surface passes its own element to pick another place.
   */
  container?: HTMLElement;
};

/** How often a connect page that cannot report back is checked on. */
const COMPLETE_POLL_MS = 2000;
/**
 * The same for Nango's Connect page: each poll lists connections at Nango,
 * whose rate limit is account-wide, and a system-browser tab never reports
 * that it closed, so an abandoned connect polls until the deadline.
 */
const NANGO_COMPLETE_POLL_MS = 5000;
// Matches the server's pending-connection lifetime.
const COMPLETE_TIMEOUT_MS = 10 * 60 * 1000;
/** How long a dialog that reported success may take to show the connection. */
const CONFIRM_ATTEMPTS = 5;
/** Polls left once the tab has closed, if the one that would see it failed. */
const CLOSED_RETRIES = 3;

function currentUserId() {
  return queryClient.getQueryData<UserInfoData>(authKeys.userInfo.queryKey)?.id;
}

/**
 * The open modal a connect starts from, if any. A modal makes the rest of the
 * page inert (the body takes no pointer events, focus stays inside it), so an
 * embedded dialog on the body could be seen but not used, and a click on it
 * would close the modal instead. The modal is the dialog holding focus, else
 * the last one opened.
 */
function defaultContainer(): HTMLElement | undefined {
  if (getComputedStyle(document.body).pointerEvents !== 'none') return;
  const focused =
    document.activeElement?.closest<HTMLElement>('[role="dialog"]');
  if (focused) return focused;
  const dialogs = document.querySelectorAll<HTMLElement>('[role="dialog"]');
  return dialogs[dialogs.length - 1];
}

/** A catalog app's key, as opposed to a server added by URL. */
const isAppKey = (key: string) => key.startsWith('app/');

const sleep = (ms: number) =>
  new Promise<void>((resolve) => setTimeout(resolve, ms));

/**
 * Connect an app, or sign in to a server added by URL: ask the server how,
 * do what it answers, then have it record the connection.
 *
 * The server answers with a page to open (consent in a popup on the web, the
 * system browser in the native apps; its completion is polled, because the
 * page cannot message this tab) or an embedded dialog with a short-lived
 * token (Pipedream's or Nango's Connect UI, in an iframe on the web and the
 * system browser in the native apps). The web never chooses between them, for
 * GitHub either: when GitHub's connection is the account link, the page the
 * server answers with is the app's own `/app/connect/github`, which starts it.
 *
 * Rejects when the server refuses or the connection fails.
 */
export async function connectConnector(
  connect: ConnectArgs
): Promise<ConnectOutcome> {
  // Read now: focus and the open modal are those of the click.
  const args = {
    ...connect,
    // A key built from stored data may name an old product.
    key: integrationKey(connect.key),
    container: connect.container ?? defaultContainer(),
  };
  // The server may answer with a page to open, which Safari only allows from
  // a tab opened inside the click: reserve one now (none in the native apps),
  // and close it again unless the answer needs it. An app's page (the
  // vendor's consent, the app's own GitHub link page) keeps
  // the link to this tab, so `finishTab` can still retire it from another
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
        popup?.close();
        return 'closed';
      }
      const outcome = await followStep(args, step, popup, span, userId);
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

async function followStep(
  args: ConnectArgs,
  step: ConnectStep,
  popup: Window | null,
  span: Span,
  userId: string | undefined
): Promise<ConnectOutcome> {
  return await match(step)
    .with({ type: 'openUrl' }, async (page) => {
      span.setAttr('connector.step', 'openUrl');
      // Without a reserved tab (native apps, or a blocked popup) the page
      // opens in the system browser or a new window.
      assignOauthUrl(popup, page.url);
      return await span.span(
        'connector.consent',
        async () => await pollCompletion(args, popup, userId, span)
      );
    })
    .with({ type: 'embeddedDialog' }, async (dialog) => {
      span.setAttr('connector.step', 'embeddedDialog');
      popup?.close();
      const open = isTauri()
        ? (await import('@core/pipedream/connect-native'))
            .openNativePipedreamConnectUI
        : openPipedreamConnectUI;
      return await connectInDialog(args, span, userId, (onEvent) =>
        open({
          token: dialog.token,
          app: dialogApp(args.key, dialog.link),
          container: args.container,
          onEvent,
        })
      );
    })
    .with({ type: 'nangoConnect' }, async (session) => {
      span.setAttr('connector.step', 'nangoConnect');
      if (isTauri()) {
        // The native webviews load no third-party pages: Connect UI opens in
        // the system browser, which cannot report back, so poll like a page.
        assignOauthUrl(popup, session.link);
        return await span.span(
          'connector.consent',
          async () =>
            await pollCompletion(
              args,
              popup,
              userId,
              span,
              NANGO_COMPLETE_POLL_MS
            )
        );
      }
      popup?.close();
      return await connectInDialog(args, span, userId, (onEvent) =>
        openNangoConnectUI({
          token: session.token,
          container: args.container,
          onEvent,
        })
      );
    })
    .exhaustive(() => {
      throw new Error('The server answered with an unknown connect step');
    });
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
  span: Span,
  pollMs = COMPLETE_POLL_MS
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
      if (currentUserId() !== userId) return 'closed';
      finishTab(tab, 'connected', span);
      return await recordConnected(result.value, args.account);
    }
    failure = result.error.some((error) => error.code === 'NOT_FOUND')
      ? undefined
      : result.error;
    if (closed && (!failure || closedRetries-- <= 0)) break;
    await sleep(pollMs);
  }
  finishTab(tab, 'error', span);
  if (failure && currentUserId() === userId)
    throw new ThrownResultError(failure);
  return 'closed';
}

/**
 * Take the consent tab off the vendor's page: send it to the page that closes
 * itself or tells the user to. The browser allows this from another origin
 * only while this tab is the consent tab's opener, so a server's tab, whose
 * opener was cut, stays where it is once it has left Macro's origins.
 */
function finishTab(
  tab: Window | null,
  status: 'connected' | 'error',
  span: Span
) {
  if (!tab || tab.closed) return;
  // A refusal throws a SecurityError, which must not fail the connect.
  const retired = navigateTab(
    tab,
    `${SERVER_HOSTS['cognition-service']}/pipedream/mcp/connect/callback?status=${status}`
  );
  span.setAttr('connector.tab_retired', retired.isOk());
}

const navigateTab = Result.fromThrowable(
  (tab: Window, url: string) => {
    tab.location.href = url;
  },
  () => ({ kind: 'navigation-refused' as const })
);

/** The recorded connector, or none while the server has nothing to record. */
async function completeOnce(args: ConnectArgs): Promise<Connector | undefined> {
  const result = await cognitionApiServiceClient.completeConnectorConnect({
    key: args.key,
    account: args.account,
  });
  if (result.isOk()) return result.value;
  if (result.error.some((error) => error.code === 'NOT_FOUND')) return;
  throw new ThrownResultError(result.error);
}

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

const parseUrl = Result.fromThrowable(
  (link: string) => new URL(link),
  () => ({ kind: 'invalid-url' as const })
);

/** What every connect dialog reports, whoever runs it. */
type DialogEvent = { type: 'success' | 'error' | 'close' };
type DialogResult = { type: 'success' | 'close' };

/** Opens a connect dialog that reports to `onEvent`; `close` removes it. */
type DialogOpener = (
  onEvent: (event: DialogEvent) => void
) => { close: () => void } | Promise<{ close: () => void }>;

/** The app the dialog's own link names (a vendor slug), else the key's slug. */
function dialogApp(key: string, link: string): string {
  const parsed = parseUrl(link);
  const fromLink = parsed.isOk() ? parsed.value.searchParams.get('app') : null;
  return fromLink ?? key.slice(key.indexOf('/') + 1);
}

/**
 * Run a connect dialog opened with the server's token. A dialog can close
 * without reporting success although the account was made (an OAuth provider
 * severs its consent popup's opener), so a close also asks the server once.
 */
async function connectInDialog(
  args: ConnectArgs,
  span: Span,
  userId: string | undefined,
  open: DialogOpener
): Promise<ConnectOutcome> {
  if (currentUserId() !== userId) return 'closed';
  let ui: { close: () => void } | undefined;
  const result = await span.span('connector.dialog', async () => {
    let settle: (result: DialogResult) => void = () => {};
    const settled = new Promise<DialogResult>((resolve) => {
      settle = resolve;
    });
    ui = await open((event) => {
      // 'error' events are shown inside the dialog itself; the user can
      // retry there or close, so they don't settle the flow.
      if (event.type !== 'error') settle({ type: event.type });
    });
    return await settled;
  });
  try {
    if (currentUserId() !== userId) return 'closed';
    span.setAttr('connector.dialog_result', result.type);
    const connector =
      result.type === 'success'
        ? await confirmConnection(args)
        : await completeOnce(args);
    if (!connector || currentUserId() !== userId) return 'closed';
    return await recordConnected(connector, args.account);
  } finally {
    ui?.close();
  }
}

/** After the dialog reports success, wait briefly for the server to see it. */
async function confirmConnection(
  args: ConnectArgs
): Promise<Connector | undefined> {
  for (let attempt = 0; attempt < CONFIRM_ATTEMPTS; attempt++) {
    const connector = await completeOnce(args);
    if (connector) return connector;
    await sleep(COMPLETE_POLL_MS);
  }
  return undefined;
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
