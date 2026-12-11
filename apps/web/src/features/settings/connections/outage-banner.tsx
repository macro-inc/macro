import { formatLocale, t } from '@app/lib/i18n';
import WarningIcon from '@icon/system/regular/warning-circle.svg';
import XIcon from '@phosphor/x.svg';
import { type Connector, useConnectors } from '@queries/connectors';
import { Button } from '@ui/components/Button';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';
import { useOutageDismissal } from './outage-dismissal';

/** Where a dismissal of the reconnect notice is remembered. */
export const REPLACED_DISMISSAL_KEY = 'macro:connections-reconnect:dismissed';
const OUTAGE_NOTICE_ID = 'connections-outage';
const REPLACED_NOTICE_ID = 'connections-reconnect';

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
 * The connections the user must connect again and can: a `mustReconnect`
 * notice on a connector the server says is connectable. Sorted by name.
 */
export function connectionsToReconnect<
  C extends Pick<Connector, 'notices' | 'connectable' | 'name'>,
>(connectors: readonly C[]): C[] {
  return connectors
    .filter(
      (connector) =>
        connector.connectable &&
        (connector.notices ?? []).some(
          (notice) => notice.kind === 'mustReconnect'
        )
    )
    .sort((a, b) => a.name.localeCompare(b.name));
}

/**
 * A calm notice on Agents, agent sessions, Home and at the top of Integrations
 * about the user's connections, from what the server says about them.
 *
 * An outage on a source the user holds a connection through shows the
 * server's copy while it lasts; with `dismissible` it has a close button, and
 * dismissing any dismissible notice hides all of them until the copy changes.
 *
 * Connections that no longer work and can be made again are named in a
 * reconnect notice until the user dismisses it (anywhere, which hides it
 * everywhere, until the list changes). Nothing shows until the list loads.
 */
export function ConnectorsOutageBanner(props: {
  class?: string;
  dismissible?: boolean;
}) {
  const connectors = useConnectors({ background: true });
  const outage = () =>
    connectors.ready() ? connectionsOutage(connectors.list()) : undefined;
  const reconnect = () =>
    connectors.ready() ? connectionsToReconnect(connectors.list()) : [];
  return (
    <>
      <OutageBanner
        class={props.class}
        dismissible={props.dismissible}
        loading={!connectors.ready()}
        outage={outage()}
      />
      <ReplacedNotice
        class={props.class}
        loading={!connectors.ready()}
        apps={reconnect()}
      />
    </>
  );
}

function OutageBanner(props: {
  class?: string;
  dismissible?: boolean;
  loading: boolean;
  outage: { id: string; message: string | undefined } | undefined;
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
      />
    </Show>
  );
}

function ReplacedNotice(props: {
  class?: string;
  loading: boolean;
  apps: readonly Pick<Connector, 'name' | 'key'>[];
}) {
  const dismissal = useOutageDismissal(
    () => ({
      enabled: props.apps.length > 0,
      loading: props.loading,
      payload: `${REPLACED_NOTICE_ID}:${props.apps.map((app) => app.key).join(',')}`,
    }),
    REPLACED_NOTICE_ID,
    REPLACED_DISMISSAL_KEY
  );
  return (
    <Show when={dismissal.visible()}>
      <ReplacedConnectionsNotice
        apps={props.apps}
        class={props.class}
        onDismiss={dismissal.dismiss}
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
 * copy. With `onDismiss`, it has a close button.
 */
export function ConnectorsOutageNotice(props: {
  class?: string;
  message?: string;
  onDismiss?: () => void;
}) {
  return (
    <ConnectorsNotice class={props.class} onDismiss={props.onDismiss}>
      {props.message || t('settingsIntegrations.connectionsOutage')}
    </ConnectorsNotice>
  );
}

/** The reconnect notice itself, ungated, naming `apps`. */
export function ReplacedConnectionsNotice(props: {
  apps: readonly Pick<Connector, 'name'>[];
  class?: string;
  onDismiss?: () => void;
}) {
  const names = () =>
    new Intl.ListFormat(formatLocale(), {
      style: 'short',
      type: 'unit',
    }).format(props.apps.map((app) => app.name));
  return (
    <ConnectorsNotice class={props.class} onDismiss={props.onDismiss}>
      {t('settingsIntegrations.replacedConnections', { apps: names() })}
    </ConnectorsNotice>
  );
}

function ConnectorsNotice(props: {
  class?: string;
  onDismiss?: () => void;
  children: string;
}) {
  return (
    <div
      role="status"
      class={cn(
        'flex items-start gap-3 rounded-xl border border-warning/30 bg-warning-bg px-4 py-3',
        props.class
      )}
    >
      <span
        aria-hidden="true"
        class="flex size-6 shrink-0 items-center justify-center rounded-full bg-warning/20 text-amber-ink"
      >
        <WarningIcon class="size-4" />
      </span>
      <p class="min-w-0 flex-1 text-pretty text-sm leading-6 text-ink">
        {props.children}
      </p>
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
