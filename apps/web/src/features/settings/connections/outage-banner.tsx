import { formatLocale, t } from '@app/lib/i18n';
import {
  type SettingsTab,
  useSettingsState,
} from '@core/constant/SettingsState';
import type { SettingsTarget } from '@core/signal/settingsTab';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import XIcon from '@phosphor/x.svg';
import {
  type Connector,
  type PreviousApp,
  useConnectors,
  usePreviousApps,
} from '@queries/connectors';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import { useOutageDismissal } from './outage-dismissal';
import { PREVIOUS_APPS_TARGET } from './previous-apps';
import {
  dismissPreviousApps,
  type PromptDismissals,
  previousAppsNoticeShown,
  usePromptDismissals,
} from './previous-apps-dismissal';

const OUTAGE_NOTICE_ID = 'connections-outage';

/**
 * The outage the server reports on the user's connections: the first
 * `outage` notice's copy, if any, and an id that changes when the copy does,
 * so a dismissed outage stays dismissed and a new one shows.
 */
export function connectionsOutage(
  connectors: readonly Pick<Connector, 'notices'>[]
): { id: string; message: string | undefined } | undefined {
  const messages = connectors.flatMap((connector) =>
    (connector.notices ?? []).flatMap((notice) =>
      notice.kind === 'outage' ? [notice.message ?? ''] : []
    )
  );
  if (messages.length === 0) return undefined;
  const message = messages.find((text) => text !== '');
  return { id: `${OUTAGE_NOTICE_ID}:${message ?? ''}`, message };
}

/**
 * The previous apps the user can connect again (from a setup Macro no longer
 * runs), by name.
 */
export function previousAppsToReconnect<
  A extends Pick<PreviousApp, 'connectable' | 'name'>,
>(apps: readonly A[]): A[] {
  return apps
    .filter((app) => app.connectable)
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** Opens a Settings page, optionally pointing out a control on it. */
export type OpenSettings = (tab: SettingsTab, target?: SettingsTarget) => void;

/** Where the outage notice leads: Settings → Integrations. */
export function openIntegrations(openSettings: OpenSettings): void {
  openSettings('Connected');
}

/**
 * Where the reconnect notice leads: Settings → Integrations, on the previous
 * apps card, expanded, with its first action (Reauthenticate) focused.
 */
export function openPreviousApps(openSettings: OpenSettings): void {
  openSettings('Connected', {
    target: PREVIOUS_APPS_TARGET,
    focusSelector: 'ul button',
  });
}

/**
 * A calm notice on Agents, agent sessions, Home and at the top of Integrations
 * about the user's connections, from what the server says about them.
 *
 * An outage on a source the user holds a connection through shows the
 * server's copy while it lasts; with `dismissible` it has a close button, and
 * dismissing any dismissible notice hides all of them until the copy changes.
 *
 * Apps from the user's previous setup that can be connected again are named
 * in a notice pointing to the card on Settings → Integrations, until the user
 * dismisses it: that hides it on every surface and device until an app it
 * never named needs reconnecting (`previous-apps-dismissal.ts`).
 * Integrations itself shows the card instead (`previousApps={false}`).
 * Nothing shows until the list loads.
 *
 * Outside Integrations (`previousApps` not false) each notice is a button
 * that opens Settings → Integrations: the reconnect notice on the card.
 */
export function ConnectorsOutageBanner(props: {
  class?: string;
  dismissible?: boolean;
  /** Point to the previous apps card; false where the card itself shows. */
  previousApps?: boolean;
  /** Opens Settings; defaults to the app's settings (tests inject one). */
  openSettings?: OpenSettings;
  /** The user's dismissed prompts; defaults to the server's (tests inject one). */
  dismissals?: PromptDismissals;
}) {
  const onIntegrations = props.previousApps === false;
  const openSettings = onIntegrations
    ? undefined
    : (props.openSettings ?? useSettingsState().openSettings);
  const connectors = useConnectors({ background: true });
  const previous = usePreviousApps({ background: true });
  const outage = () =>
    connectors.ready() ? connectionsOutage(connectors.list()) : undefined;
  const reconnect = () =>
    previous.isSuccess ? previousAppsToReconnect(previous.data) : [];
  return (
    <>
      <OutageBanner
        class={props.class}
        dismissible={props.dismissible}
        loading={!connectors.ready()}
        outage={outage()}
        onOpen={openSettings && (() => openIntegrations(openSettings))}
      />
      <Show when={!onIntegrations}>
        <ReplacedNotice
          class={props.class}
          apps={reconnect()}
          dismissals={props.dismissals}
          onOpen={openSettings && (() => openPreviousApps(openSettings))}
        />
      </Show>
    </>
  );
}

function OutageBanner(props: {
  class?: string;
  dismissible?: boolean;
  loading: boolean;
  outage: { id: string; message: string | undefined } | undefined;
  onOpen?: () => void;
}) {
  const dismissal = useOutageDismissal(
    () => ({
      enabled: props.outage !== undefined,
      loading: props.loading,
      payload: props.outage?.id,
    }),
    OUTAGE_NOTICE_ID
  );
  const visible = () =>
    props.outage !== undefined && (!props.dismissible || dismissal.visible());
  return (
    <Show when={visible()}>
      <ConnectorsOutageNotice
        class={props.class}
        message={props.outage?.message}
        onDismiss={props.dismissible ? dismissal.dismiss : undefined}
        onOpen={props.onOpen}
      />
    </Show>
  );
}

function ReplacedNotice(props: {
  class?: string;
  apps: readonly Pick<PreviousApp, 'name' | 'slug'>[];
  dismissals?: PromptDismissals;
  onOpen?: () => void;
}) {
  const dismissals = props.dismissals ?? usePromptDismissals();
  const visible = () =>
    previousAppsNoticeShown(props.apps, dismissals.isDismissed) === true;
  return (
    <Show when={visible()}>
      <ReplacedConnectionsNotice
        apps={props.apps}
        class={props.class}
        onDismiss={() => dismissPreviousApps(props.apps, dismissals.dismiss)}
        onOpen={props.onOpen}
      />
    </Show>
  );
}

/**
 * Keeps a mouse press on the close button from taking the keyboard: the
 * notice goes away under it, and focus would fall to the page.
 */
const keepKeyboard = (event: MouseEvent) => event.preventDefault();

/**
 * The outage notice itself, ungated: the server's `message`, or the default
 * copy. With `onDismiss`, it has a close button; with `onOpen`, the notice
 * is a button that calls it.
 */
export function ConnectorsOutageNotice(props: {
  class?: string;
  message?: string;
  onDismiss?: () => void;
  onOpen?: () => void;
}) {
  return (
    <ConnectorsNotice
      class={props.class}
      onDismiss={props.onDismiss}
      onOpen={props.onOpen}
    >
      {props.message || t('settingsIntegrations.connectionsOutage')}
    </ConnectorsNotice>
  );
}

/** The previous apps notice itself, ungated, naming `apps`. */
export function ReplacedConnectionsNotice(props: {
  apps: readonly Pick<PreviousApp, 'name'>[];
  class?: string;
  onDismiss?: () => void;
  onOpen?: () => void;
}) {
  const names = () =>
    new Intl.ListFormat(formatLocale(), {
      style: 'short',
      type: 'unit',
    }).format(props.apps.map((app) => app.name));
  return (
    <ConnectorsNotice
      class={props.class}
      onDismiss={props.onDismiss}
      onOpen={props.onOpen}
    >
      {t('settingsIntegrations.previousAppsNotice', { apps: names() })}
    </ConnectorsNotice>
  );
}

function ConnectorsNotice(props: {
  class?: string;
  onDismiss?: () => void;
  onOpen?: () => void;
  children: string;
}) {
  const Content = () => (
    <>
      <span
        aria-hidden="true"
        class="flex size-6 shrink-0 items-center justify-center rounded-full bg-warning/20 text-amber-ink"
      >
        <WarningIcon class="size-4" />
      </span>
      <span class="min-w-0 flex-1 text-pretty text-sm leading-6 text-ink group-hover:underline">
        {props.children}
      </span>
    </>
  );
  return (
    <div
      role="status"
      class={cn(
        'flex items-start gap-3 rounded-xl border border-warning/30 bg-warning-bg px-4 py-3',
        props.class
      )}
    >
      <Show
        when={props.onOpen}
        fallback={
          <div class="flex min-w-0 flex-1 items-start gap-3">
            <Content />
          </div>
        }
      >
        {(onOpen) => (
          <button
            type="button"
            class="group flex min-w-0 flex-1 items-start gap-3 rounded-lg text-left outline-none focus-visible:ring-2 focus-visible:ring-accent"
            onClick={() => onOpen()()}
          >
            <Content />
            <CaretRightIcon
              aria-hidden="true"
              class="size-4 shrink-0 self-center text-ink-muted"
            />
          </button>
        )}
      </Show>
      <Show when={props.onDismiss}>
        <Button
          variant="ghost"
          size="icon-xs"
          class="shrink-0 self-center touch:before:absolute touch:before:-inset-1.5 touch:before:content-['']"
          aria-label={t('common.dismiss')}
          onClick={() => props.onDismiss?.()}
          onMouseDown={keepKeyboard}
        >
          <XIcon class="size-4" aria-hidden="true" />
        </Button>
      </Show>
    </div>
  );
}
