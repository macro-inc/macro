import { SERVER_HOSTS } from '@core/constant/servers';
import {
  openPipedreamConnectUI,
  type PipedreamConnectEvent,
  type PipedreamConnectUI,
} from '@core/pipedream/connect-ui';
import { assignOauthUrl, reserveOauthPopup } from '@core/pipedream/oauth-popup';
import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import {
  type ResultError,
  ThrownResultError,
  throwOnErr,
} from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { authKeys } from '@queries/auth/keys';
import type { UserInfoData } from '@queries/auth/user-info';
import { queryClient } from '@queries/client';
import { cognitionApiServiceClient } from '@service-cognition/client';
import type {
  Connector,
  ConnectStep,
} from '@service-cognition/generated/schemas';
import {
  IntegrationConnectResultsDocument,
  type IntegrationConnectResultsSubscription,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlSoupClient,
  subscribeGraphqlSoupReconnected,
} from '@service-storage/graphql-soup';
import { hashKey } from '@tanstack/solid-query';
import { Result } from 'neverthrow';
import { match } from 'ts-pattern';
import { pipe, subscribe } from 'wonka';
import {
  invalidateConnectors,
  readConnectors,
  upsertConnector,
} from './connectors';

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
   * Where an embedded connect dialog mounts; `document.body` by default. A
   * surface inside a modal passes the modal's content so the dialog stays
   * usable under its focus trap.
   */
  container?: HTMLElement;
};

// Matches the server's pending-connection lifetime.
const COMPLETE_TIMEOUT_MS = 10 * 60 * 1000;
/** How often a dialog that reported success asks for the connection. */
const CONFIRM_POLL_MS = 2000;
/** How long a dialog that reported success may take to show the connection. */
const CONFIRM_ATTEMPTS = 5;
/** The first wait before a results stream that errored opens again. */
const RESUBSCRIBE_DELAY_MS = 3000;
/** The longest wait between attempts to open a results stream that errors. */
const RESUBSCRIBE_MAX_DELAY_MS = 60 * 1000;
/**
 * How long after the window returns to the front it asks the server. A
 * consent tab that closes itself hands focus back as its result is on its
 * way; the pushed result should settle first, since a check records again.
 */
const FOCUS_CHECK_GRACE_MS = 3000;

const USER_INFO_HASH = hashKey(authKeys.userInfo.queryKey);

type ConnectResult =
  IntegrationConnectResultsSubscription['integrationConnectResults'];

/** What ended a wait for the server's result; recorded on the span. */
type SettledBy =
  | 'result'
  | 'check'
  | 'tab_closed'
  | 'deadline'
  | 'user_changed';

/** Where `finishTab` sends a consent tab still open once the connect settles. */
type TabStatus = 'connected' | 'error';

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
 * The server answers with a page to open (consent in a popup on the web, the
 * system browser in the native apps; the server records the connection when
 * the page's redirect reaches it and pushes the result to this tab, because
 * the page cannot message it) or an embedded dialog with a short-lived
 * token (Pipedream's Connect UI, in an iframe on the web and the system
 * browser in the native apps). The web never chooses between them, for
 * GitHub either: when GitHub's connection is the account link, the page the
 * server answers with is the app's own `/app/connect/github`, which starts it.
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
      // Listen before the page opens, so a result can't arrive unheard.
      // Without a reserved tab (native apps, or a blocked popup) the page
      // opens in the system browser or a new window.
      const outcome = awaitConnectResult(args, popup, userId, span, () =>
        assignOauthUrl(popup, page.url)
      );
      return await span.span('connector.consent', async () => await outcome);
    })
    .with({ type: 'embeddedDialog' }, async (dialog) => {
      span.setAttr('connector.step', 'embeddedDialog');
      popup?.close();
      return await connectInDialog(args, dialog, span, userId);
    })
    .exhaustive(() => {
      throw new Error('The server answered with an unknown connect step');
    });
}

/**
 * Wait for the server's result of a connect finished on a page: the server
 * records the connection itself when the page's redirect reaches its callback,
 * and pushes the result (`integrationConnectResults`) to the user's tabs.
 * `openPage` runs once the results stream is open.
 *
 * Nothing here asks the server on a timer. A result may be missed while the
 * stream is down, and an app overlaid on another may report under a different
 * key, so the server is asked once (`checkOnce`) when the stream comes back,
 * when another key reports connected, and a moment after the window returns
 * to the foreground (the native apps come back from the system browser that
 * way, as does a tab when its consent tab closes) unless a result came first.
 * A connect for a managed account settles on such a check: its result is
 * published to that account, not to the viewer whose stream this is.
 *
 * Success is never read from the consent tab: only the server's result or its
 * answer to a check says the connection exists (a closed tab only ends a wait
 * the server has nothing for). Once settled, `finishTab` retires the tab if it
 * is still open; an app's tab keeps its opener for that alone.
 */
async function awaitConnectResult(
  args: ConnectArgs,
  tab: Window | null,
  userId: string | undefined,
  span: Span,
  openPage: () => void
): Promise<ConnectOutcome> {
  const { key, account } = args;
  const settled = await new Promise<() => Promise<ConnectOutcome>>(
    (resolve, reject) => {
      const cleanups: (() => void)[] = [];
      let done = false;
      let checking = false;
      let checks = 0;
      // The last failed check, the failure if the deadline passes.
      let failure: ResultError[] | undefined;
      let stopStream: (() => void) | undefined;
      let resubscribeDelay = RESUBSCRIBE_DELAY_MS;

      const stop = () => {
        done = true;
        stopStream?.();
        for (const cleanup of cleanups.splice(0)) cleanup();
      };
      // The first event to settle wins; the outcome runs once all is cleaned
      // up, and the tab is retired whatever it was.
      const settle = (
        by: SettledBy,
        tabStatus: TabStatus,
        outcome: () => Promise<ConnectOutcome>
      ) => {
        if (done) return;
        stop();
        span.setAttr('connector.settled_by', by);
        span.setAttr('connector.checks', checks);
        finishTab(tab, tabStatus, span);
        resolve(outcome);
      };
      const closeIfSignedOut = () => {
        if (currentUserId() === userId) return false;
        settle('user_changed', 'error', async () => 'closed');
        return true;
      };

      const checkOnce = async () => {
        if (done || checking) return;
        checking = true;
        checks++;
        const closed = tab?.closed ?? false;
        const result = await cognitionApiServiceClient.completeConnectorConnect(
          { key, account }
        );
        checking = false;
        if (done || closeIfSignedOut()) return;
        if (result.isOk()) {
          const connector = result.value;
          settle(
            'check',
            'connected',
            async () => await recordConnected(connector, account)
          );
          return;
        }
        if (result.error.some((error) => error.code === 'NOT_FOUND')) {
          failure = undefined;
          if (closed) settle('tab_closed', 'error', async () => 'closed');
          return;
        }
        failure = result.error;
      };
      const check = () => fireAndForget(checkOnce(), 'connector-connect-check');

      const onResult = (result: ConnectResult) => {
        if (closeIfSignedOut()) return;
        // The stream carries the viewer's own results, so one for a managed
        // account's connect, like one under another key, is only a hint.
        if (result.connectorKey !== key || account !== undefined) {
          if (result.outcome === 'CONNECTED') check();
          return;
        }
        match(result.outcome)
          .with('CONNECTED', () =>
            settle('result', 'connected', async () => await readConnected(key))
          )
          .with('REJECTED', () =>
            settle('result', 'error', async () => 'closed')
          )
          .with('FAILED', () =>
            settle('result', 'error', async () => {
              throw new Error('The connection failed');
            })
          )
          .exhaustive(() => {});
      };

      const openStream = () => {
        stopStream?.();
        const { unsubscribe } = pipe(
          getGraphqlSoupClient().subscription(
            IntegrationConnectResultsDocument,
            {}
          ),
          subscribe((result) => {
            if (done) return;
            if (result.error) {
              unsubscribe();
              const retry = setTimeout(() => {
                if (done) return;
                openStream();
                // A result may have come while the stream was down.
                check();
              }, resubscribeDelay);
              cleanups.push(() => clearTimeout(retry));
              resubscribeDelay = Math.min(
                resubscribeDelay * 2,
                RESUBSCRIBE_MAX_DELAY_MS
              );
              return;
            }
            const payload = result.data?.integrationConnectResults;
            if (payload) onResult(payload);
          })
        );
        stopStream = unsubscribe;
      };

      // One pending check at most; a newer return to the front restarts it.
      let focusCheck: ReturnType<typeof setTimeout> | undefined;
      cleanups.push(() => clearTimeout(focusCheck));
      const onFocus = () => {
        clearTimeout(focusCheck);
        focusCheck = setTimeout(check, FOCUS_CHECK_GRACE_MS);
      };
      const onVisibility = () => {
        if (document.visibilityState === 'visible') onFocus();
      };

      openStream();
      cleanups.push(
        // The socket came back: a result may have been missed meanwhile.
        subscribeGraphqlSoupReconnected(check),
        queryClient.getQueryCache().subscribe((event) => {
          if (event.query.queryHash === USER_INFO_HASH) closeIfSignedOut();
        })
      );
      window.addEventListener('focus', onFocus);
      document.addEventListener('visibilitychange', onVisibility);
      cleanups.push(() => {
        window.removeEventListener('focus', onFocus);
        document.removeEventListener('visibilitychange', onVisibility);
      });
      const deadline = setTimeout(() => {
        const failed = failure;
        settle('deadline', 'error', async () => {
          if (failed) throw new ThrownResultError(failed);
          return 'closed';
        });
      }, COMPLETE_TIMEOUT_MS);
      cleanups.push(() => clearTimeout(deadline));

      try {
        openPage();
      } catch (error) {
        stop();
        reject(error);
      }
    }
  );
  return await settled();
}

/**
 * The connector the server reported connected, read from the list without
 * recording it again: the server already did.
 */
async function readConnected(key: string): Promise<ConnectOutcome> {
  const connector = (await readConnectors()).find((row) => row.key === key);
  if (!connector)
    throw new Error('The connection was reported but is not listed');
  upsertConnector(connector);
  if (connector.status !== 'connected')
    throw new Error('The connection was recorded but is not usable');
  return 'connected';
}

/**
 * Take the consent tab off the vendor's page: send it to the page that closes
 * itself or tells the user to. The browser allows this from another origin
 * only while this tab is the consent tab's opener, so a server's tab, whose
 * opener was cut, stays where it is once it has left Macro's origins.
 */
function finishTab(tab: Window | null, status: TabStatus, span: Span) {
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

type DialogResult = Exclude<PipedreamConnectEvent, { type: 'error' }>;

/** The app the dialog's own link names (a vendor slug), else the key's slug. */
function dialogApp(key: string, link: string): string {
  const parsed = parseUrl(link);
  const fromLink = parsed.isOk() ? parsed.value.searchParams.get('app') : null;
  return fromLink ?? key.slice(key.indexOf('/') + 1);
}

/**
 * Run the embedded connect dialog with the server's token. A dialog can close
 * without reporting success although the account was made (an OAuth provider
 * severs its consent popup's opener), so a close also asks the server once.
 */
async function connectInDialog(
  args: ConnectArgs,
  dialog: Extract<ConnectStep, { type: 'embeddedDialog' }>,
  span: Span,
  userId: string | undefined
): Promise<ConnectOutcome> {
  const openDialog = isTauri()
    ? (await import('@core/pipedream/connect-native'))
        .openNativePipedreamConnectUI
    : openPipedreamConnectUI;
  if (currentUserId() !== userId) return 'closed';
  let ui: PipedreamConnectUI | undefined;
  const result = await span.span(
    'connector.dialog',
    async () =>
      await new Promise<DialogResult>((resolve) => {
        ui = openDialog({
          token: dialog.token,
          app: dialogApp(args.key, dialog.link),
          container: args.container,
          // 'error' events are shown inside the dialog itself; the user can
          // retry there or close, so they don't settle the flow.
          onEvent: (event) => {
            if (event.type !== 'error') resolve(event);
          },
        });
      })
  );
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
    await sleep(CONFIRM_POLL_MS);
  }
  return undefined;
}
