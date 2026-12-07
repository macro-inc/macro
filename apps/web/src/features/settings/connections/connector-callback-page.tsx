import { t } from '@app/lib/i18n';
import { useIsAuthenticated } from '@core/auth';
import { toast } from '@core/component/Toast/Toast';
import {
  callbackTarget,
  holdForSignIn,
  takeCapturedCallback,
  takeHeldCallback,
} from '@core/connectors/callback-params';
import { announceConnectResult } from '@core/connectors/connect-channel';
import { fireAndForget } from '@core/util/fireAndForget';
import { setPostLoginRedirect } from '@core/util/postLoginRedirect';
import { confirmConnectorCallback } from '@queries/connectors';
import { useNavigate } from '@solidjs/router';
import { Button } from '@ui';
import { createEffect, createSignal, Match, on, Switch } from 'solid-js';
import { finishConnectorCallback } from './connector-callback';

const INTEGRATIONS_PATH = '/settings/connections';

/** How long the tab that began the connect has to take the result. */
const HAND_BACK_MS = 1000;

type Shown = 'finishing' | 'connected' | 'failed';

/**
 * Where the connector service's hosted connect flow returns
 * (`/app/connectors/callback/{kind}/{id}[/{account}]`). It records the
 * connection for the signed-in user, then hands the result to the tab that
 * began the connect and closes; when no tab takes it (the connect ran in
 * this tab, or in the system browser for the native apps) it goes to
 * Settings → Integrations and says how it went. Signed out, it sends the
 * user to sign in and finishes on the way back.
 */
export function ConnectorCallbackPage() {
  const navigate = useNavigate();
  const isAuthenticated = useIsAuthenticated();
  const [shown, setShown] = createSignal<Shown>('finishing');
  const backToSettings = () => navigate(INTEGRATIONS_PATH, { replace: true });

  async function run(signedIn: boolean) {
    const phase = await finishConnectorCallback({
      target: callbackTarget(window.location.pathname),
      signedIn,
      takeCaptured: takeCapturedCallback,
      takeHeld: takeHeldCallback,
      holdForSignIn,
      confirm: confirmConnectorCallback,
      announce: async (result) =>
        await announceConnectResult(result, { ackWithinMs: HAND_BACK_MS }),
    });
    if (phase.kind === 'sign-in') {
      // The address bar no longer holds the session or its code.
      setPostLoginRedirect(window.location.href);
      navigate('/login', { replace: true });
      return;
    }
    setShown(phase.outcome);
    if (phase.handedBack) {
      // Closes a tab a script opened; any other stays, saying it may close.
      window.close();
      return;
    }
    if (phase.outcome === 'connected')
      toast.success(t('connectorCallback.connectedToast'));
    else toast.failure(t('connectorCallback.failedToast'));
    backToSettings();
  }

  // Runs once, when the browser knows whether anyone is signed in.
  createEffect(
    on(isAuthenticated, (authenticated, previous) => {
      if (authenticated === undefined || previous !== undefined) return;
      fireAndForget(run(authenticated), 'connector-callback');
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
