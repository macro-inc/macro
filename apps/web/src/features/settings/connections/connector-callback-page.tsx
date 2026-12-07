import { t } from '@app/lib/i18n';
import { takeCapturedCallback } from '@core/connectors/connector-callback';
import { useIsAuthenticated } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { finishConnectorCallback } from '@queries/connectors';
import { useNavigate } from '@solidjs/router';
import { Button } from '@ui';
import { createEffect, createSignal, Match, on, Switch } from 'solid-js';

const INTEGRATIONS_PATH = '/settings/connections';

type Shown = 'finishing' | 'connected' | 'failed';

/**
 * Where the connector service sends the browser back after consent
 * (`/app/connectors/callback`). It posts the redirect to the server, which
 * redeems it for the signed-in user who started the connect, then closes
 * the tab the connect opened; the app's tab, polling for the connection,
 * picks it up. Signed out, or for anyone else's connect, it fails.
 */
export function ConnectorCallbackPage() {
  const navigate = useNavigate();
  const isAuthenticated = useIsAuthenticated();
  const [shown, setShown] = createSignal<Shown>('finishing');
  const backToSettings = () => navigate(INTEGRATIONS_PATH, { replace: true });

  async function finish(signedIn: boolean) {
    const outcome = await Telemetry.span('connector.callback', async (span) => {
      const callback = takeCapturedCallback();
      if (!callback || !signedIn) {
        span.setAttr('connector.outcome', callback ? 'signed-out' : 'missing');
        return 'failed' as const;
      }
      span.setAttr(
        'connector.callback_kind',
        callback.code !== undefined ? 'code' : 'error'
      );
      const finished = await finishConnectorCallback(callback);
      const outcome = finished.connected
        ? ('connected' as const)
        : ('failed' as const);
      span.setAttr('connector.outcome', outcome);
      if (finished.key?.startsWith('app/'))
        span.setAttr('connector.app_slug', finished.key.slice(4));
      return outcome;
    });
    setShown(outcome);
    // Closes the tab the connect opened; any other stays and says so.
    if (outcome === 'connected') window.close();
  }

  // Runs once, when the browser knows whether anyone is signed in.
  createEffect(
    on(isAuthenticated, (authenticated, previous) => {
      if (authenticated === undefined || previous !== undefined) return;
      fireAndForget(finish(authenticated), 'connector-callback');
    })
  );

  return (
    <div class="flex h-full flex-col items-center justify-center gap-4 p-6 text-center">
      <Switch>
        <Match when={shown() === 'finishing'}>
          <p class="text-sm text-ink-muted" role="status">
            {t('connectorCallback.finishing')}
          </p>
        </Match>
        <Match when={shown() === 'connected'}>
          <p class="text-sm text-ink" role="status">
            {t('connectorCallback.connected')}
          </p>
          <Button variant="secondary" size="sm" onClick={backToSettings}>
            {t('connectorCallback.backToSettings')}
          </Button>
        </Match>
        <Match when={shown() === 'failed'}>
          <p class="text-sm text-ink" role="alert">
            {t('connectorCallback.failed')}
          </p>
          <Button variant="secondary" size="sm" onClick={backToSettings}>
            {t('connectorCallback.backToSettings')}
          </Button>
        </Match>
      </Switch>
    </div>
  );
}
