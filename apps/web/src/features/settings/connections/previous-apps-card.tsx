import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { ConnectorIcon } from '@core/connectors/ConnectorIcon';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import XIcon from '@phosphor/x.svg';
import {
  appConnectorKey,
  type PreviousApp,
  useForgetPreviousAppsMutation,
  usePreviousApps,
} from '@queries/connectors';
import { Button, confirmDialog } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { ConnectAction } from '../integration-ui';
import { previousAppGroups, setUpInEmail } from './previous-apps';

/**
 * The apps the user connected through a setup Macro no longer runs, on
 * Settings → Integrations: one collapsed card, each app with a Reconnect
 * that runs the normal connect, or a plain line when Macro no longer offers
 * it. An app leaves once it is connected again. Dismissing the card forgets
 * the old connections for good (nothing is revoked), so it never comes back.
 */
export function PreviousAppsCard(props: { onOpenEmailSettings: () => void }) {
  const previous = usePreviousApps();
  const forget = useForgetPreviousAppsMutation();
  const [open, setOpen] = createSignal(false);
  const apps = () => (previous.isSuccess ? previous.data : []);
  const groups = () => previousAppGroups(apps());

  async function dismiss() {
    const confirmed = await confirmDialog({
      title: t('settingsIntegrations.previousAppsDismissTitle'),
      body: t('settingsIntegrations.previousAppsDismissBody'),
      confirmLabel: t('settingsIntegrations.previousAppsDismissConfirm'),
    });
    if (!confirmed) return;
    forget.mutate(undefined, {
      onError: () =>
        toast.failure(t('settingsIntegrations.previousAppsDismissFailed')),
    });
  }

  return (
    <Show when={apps().length > 0}>
      <section
        aria-label={t('settingsIntegrations.previousAppsTitle')}
        class="rounded-xl border border-ink/10"
      >
        <div class="flex items-center gap-2 px-3 py-2">
          <button
            type="button"
            class="flex min-w-0 flex-1 items-center gap-2 rounded-md py-1 text-left outline-none focus-visible:bg-ink/6"
            aria-expanded={open()}
            onClick={() => setOpen((value) => !value)}
          >
            <Show
              when={open()}
              fallback={<CaretRightIcon class="size-3.5 shrink-0" />}
            >
              <CaretDownIcon class="size-3.5 shrink-0" />
            </Show>
            <span class="min-w-0 flex-1 truncate text-sm font-medium text-ink">
              {t('settingsIntegrations.previousAppsTitle')}
            </span>
            <span class="shrink-0 text-xs text-ink-muted">
              {groups().reconnect.length > 0
                ? t('settingsIntegrations.previousAppsToReconnect', {
                    count: groups().reconnect.length,
                  })
                : t('settingsIntegrations.previousAppsNothingToReconnect')}
            </span>
          </button>
          <Button
            variant="ghost"
            size="icon-xs"
            aria-label={t('settingsIntegrations.previousAppsDismiss')}
            disabled={forget.isPending}
            onClick={() => fireAndForget(dismiss(), 'connections-settings')}
          >
            <XIcon class="size-4" aria-hidden="true" />
          </Button>
        </div>
        <Show when={open()}>
          <ul class="flex flex-col border-t border-ink/5 px-3 py-1">
            <For each={groups().reconnect}>
              {(app) => <ReconnectRow app={app} />}
            </For>
            <For each={groups().unavailable}>
              {(app) => (
                <UnavailableRow
                  app={app}
                  onOpenEmailSettings={props.onOpenEmailSettings}
                />
              )}
            </For>
          </ul>
        </Show>
      </section>
    </Show>
  );
}

function AppLabel(props: { app: PreviousApp }) {
  return (
    <>
      <ConnectorIcon
        appSlug={props.app.slug}
        iconUrl={props.app.iconUrl}
        name={props.app.name}
        class="size-5 shrink-0"
      />
      <span class="min-w-0 flex-1 truncate text-sm text-ink">
        {props.app.name}
      </span>
    </>
  );
}

function ReconnectRow(props: { app: PreviousApp }) {
  const { connect, busy } = createConnectAction({
    key: () => appConnectorKey(props.app.slug),
    name: () => props.app.name,
  });
  return (
    <li class="flex min-h-10 items-center gap-3 py-1">
      <AppLabel app={props.app} />
      <ConnectAction
        label={t('settingsIntegrations.reconnect')}
        ariaLabel={t('settingsIntegrations.reconnectNamed', {
          app: props.app.name,
        })}
        onClick={() => fireAndForget(connect(), 'connections-settings')}
        loading={busy()}
      />
    </li>
  );
}

function UnavailableRow(props: {
  app: PreviousApp;
  onOpenEmailSettings: () => void;
}) {
  return (
    <li class="flex min-h-10 items-center gap-3 py-1">
      <AppLabel app={props.app} />
      <Show
        when={setUpInEmail(props.app.slug)}
        fallback={
          <span class="shrink-0 text-xs text-ink-muted">
            {t('settingsIntegrations.previousAppsUnavailable')}
          </span>
        }
      >
        <ConnectAction
          label={t('settingsIntegrations.previousAppsUseEmail')}
          variant="neutral"
          onClick={props.onOpenEmailSettings}
        />
      </Show>
    </li>
  );
}
