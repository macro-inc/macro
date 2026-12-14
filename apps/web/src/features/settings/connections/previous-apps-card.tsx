import { formatLocale, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { ConnectorIcon } from '@core/connectors/ConnectorIcon';
import { createConnectAction } from '@core/connectors/connect-action';
import { settingsTarget } from '@core/signal/settingsTab';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import {
  appConnectorKey,
  type PreviousApp,
  useConnectorCatalogAppsQuery,
  useForgetPreviousAppsMutation,
  usePreviousApps,
} from '@queries/connectors';
import { useEmailLinksQuery } from '@queries/email/link';
import { Button, cn, confirmDialog } from '@ui';
import { createEffect, createSignal, For, type JSX, on, Show } from 'solid-js';
import { ConnectAction } from '../integration-ui';
import {
  PREVIOUS_APPS_TARGET,
  previousAppRows,
  previousAppsActionable,
} from './previous-apps';

/**
 * The apps the user connected through a setup Macro no longer runs, on
 * Settings → Integrations: one collapsed card, "You need to reauthenticate N
 * apps". Expanded, each app the user can connect again has Reauthenticate
 * (the normal connect, in place); email and calendar apps point to Settings
 * → Email unless that mail already syncs; apps Macro no longer offers follow,
 * muted. The card goes once nothing is left to do; Dismiss forgets the old
 * connections for good (nothing is revoked).
 */
export function PreviousAppsCard(props: { onOpenEmailSettings: () => void }) {
  const previous = usePreviousApps();
  const emailLinks = useEmailLinksQuery();
  const forget = useForgetPreviousAppsMutation();
  const [open, setOpen] = createSignal(false);
  // A notice elsewhere that opens this card (PREVIOUS_APPS_TARGET) expects
  // it expanded, so the user lands on Reauthenticate.
  createEffect(
    on(settingsTarget, (request) => {
      if (request?.target === PREVIOUS_APPS_TARGET) setOpen(true);
    })
  );
  const linkedEmail = () =>
    new Set<string>(
      emailLinks.isSuccess
        ? emailLinks.data.links.map((link) => link.provider)
        : []
    );
  // Until the user's mail links load, an email row could show for mail that
  // already syncs: wait for them.
  const rows = () =>
    previous.isSuccess && (emailLinks.isSuccess || emailLinks.isError)
      ? previousAppRows(previous.data, linkedEmail())
      : { reauth: [], email: [], unavailable: [] };
  const count = () => rows().reauth.length;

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
    <Show when={previousAppsActionable(rows())}>
      <section
        aria-label={t('settingsIntegrations.previousAppsTitle')}
        data-settings-target={PREVIOUS_APPS_TARGET}
        class="rounded-xl border border-ink/10"
      >
        <button
          type="button"
          class="flex w-full items-center gap-2 rounded-xl px-4 py-3 text-left outline-none focus-visible:bg-ink/6"
          aria-expanded={open()}
          onClick={() => setOpen((value) => !value)}
        >
          <span class="min-w-0 flex-1 truncate text-sm font-medium text-ink">
            {count() > 0
              ? t('settingsIntegrations.previousAppsReauthTitle', {
                  count: count(),
                })
              : t('settingsIntegrations.previousAppsEmailTitle')}
          </span>
          <CaretDownIcon
            aria-hidden="true"
            class={cn(
              'size-4 shrink-0 text-ink-muted transition-transform',
              !open() && '-rotate-90'
            )}
          />
        </button>
        <Show when={open()}>
          <ul class="flex flex-col border-t border-ink/5 px-4 py-1">
            <For each={rows().reauth}>{(app) => <ReauthRow app={app} />}</For>
            <Show when={rows().email.length > 0}>
              <EmailRow
                apps={rows().email}
                onOpenEmailSettings={props.onOpenEmailSettings}
              />
            </Show>
            <For each={rows().unavailable}>
              {(app) => (
                <AppRow app={app} muted>
                  <span class="shrink-0 text-xs text-ink-muted">
                    {t('settingsIntegrations.previousAppsUnavailable')}
                  </span>
                </AppRow>
              )}
            </For>
          </ul>
          <div class="flex justify-end border-t border-ink/5 px-3 py-2">
            <Button
              variant="ghost"
              size="sm"
              disabled={forget.isPending}
              onClick={() => fireAndForget(dismiss(), 'connections-settings')}
            >
              {t('settingsIntegrations.previousAppsDismiss')}
            </Button>
          </div>
        </Show>
      </section>
    </Show>
  );
}

/**
 * An app's icon as the integrations list shows it: the catalog's, else the
 * one the server sent with the app, else its bundled logo or a monogram.
 */
function PreviousAppIcon(props: { app: PreviousApp }) {
  const catalog = useConnectorCatalogAppsQuery();
  const iconUrl = () =>
    (catalog.isSuccess ? catalog.data.get(props.app.slug)?.iconUrl : null) ??
    props.app.iconUrl;
  return (
    <ConnectorIcon
      appSlug={props.app.slug}
      iconUrl={iconUrl()}
      name={props.app.name}
      class="size-5 shrink-0"
    />
  );
}

function AppRow(props: {
  app: PreviousApp;
  name?: string;
  muted?: boolean;
  children: JSX.Element;
}) {
  return (
    <li
      class={cn(
        'flex min-h-10 items-center gap-3 py-1',
        props.muted && 'opacity-60'
      )}
    >
      <PreviousAppIcon app={props.app} />
      <span class="min-w-0 flex-1 truncate text-sm text-ink">
        {props.name ?? props.app.name}
      </span>
      {props.children}
    </li>
  );
}

function ReauthRow(props: { app: PreviousApp }) {
  const { connect, busy } = createConnectAction({
    key: () => appConnectorKey(props.app.slug),
    name: () => props.app.name,
  });
  return (
    <AppRow app={props.app}>
      <ConnectAction
        label={t('settingsIntegrations.reauthenticate')}
        ariaLabel={t('settingsIntegrations.reauthenticateNamed', {
          app: props.app.name,
        })}
        variant="neutral"
        onClick={() => fireAndForget(connect(), 'connections-settings')}
        loading={busy()}
      />
    </AppRow>
  );
}

/** One row for every email and calendar app: Settings → Email sets them up. */
function EmailRow(props: {
  apps: readonly PreviousApp[];
  onOpenEmailSettings: () => void;
}) {
  const names = () =>
    new Intl.ListFormat(formatLocale(), {
      style: 'long',
      type: 'conjunction',
    }).format(props.apps.map((app) => app.name));
  return (
    <AppRow app={props.apps[0]!} name={names()}>
      <ConnectAction
        label={t('settingsIntegrations.previousAppsUseEmail')}
        variant="neutral"
        onClick={props.onOpenEmailSettings}
      />
    </AppRow>
  );
}
