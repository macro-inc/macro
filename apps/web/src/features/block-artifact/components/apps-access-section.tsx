import { t } from '@app/lib/i18n';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import { appConnectorKey, useConnectors } from '@queries/connectors';
import { Button } from '@ui';
import { For, Show } from 'solid-js';
import { appName } from '../bridge/dialogs';

/** One app the page uses, with whether you connected it, or Connect. */
function AppRow(props: { slug: string; connected: boolean }) {
  const action = createConnectAction({
    key: () => appConnectorKey(props.slug),
    name: () => appName(props.slug),
  });
  return (
    <li class="flex min-h-8 items-center justify-between gap-2">
      <span class="min-w-0 truncate">{appName(props.slug)}</span>
      <Show
        when={!props.connected}
        fallback={
          <span class="text-xs text-ink-muted">
            {t('artifactAccess.appConnected')}
          </span>
        }
      >
        <Button
          variant="secondary"
          size="sm"
          disabled={action.busy()}
          // Started inside the click, so a sign-in popup may open.
          onClick={() =>
            fireAndForget(action.connect(), 'artifact-app-connect')
          }
        >
          {t('artifactAccess.connectApp')}
        </Button>
      </Show>
    </li>
  );
}

/**
 * The Access tab's "Apps it uses as you": each connected app the version
 * calls as its viewer, whether you have connected it, and that Macro asks
 * you before each change in it.
 */
export function AppsAccessSection(props: { apps: readonly string[] }) {
  return (
    <Show when={props.apps.length > 0}>
      <section class="flex flex-col gap-1">
        <h3 class="text-xs text-ink-muted">{t('artifactAccess.appsTitle')}</h3>
        <p>{t('artifactAccess.appsBody')}</p>
        <AppList apps={props.apps} />
      </section>
    </Show>
  );
}

/** The apps, read against the viewer's connections only when there are any. */
function AppList(props: { apps: readonly string[] }) {
  const connectors = useConnectors();
  return (
    <ul class="flex flex-col gap-1">
      <For each={props.apps}>
        {(slug) => (
          <AppRow
            slug={slug}
            connected={
              connectors.ready() && connectors.appStatus(slug) === 'connected'
            }
          />
        )}
      </For>
    </ul>
  );
}
