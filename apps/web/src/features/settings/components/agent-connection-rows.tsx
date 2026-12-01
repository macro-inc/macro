import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { ConnectedAppIcon } from '@core/connectors/ConnectedAppIcon';
import { ConnectorIcon } from '@core/connectors/ConnectorIcon';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import PlugIcon from '@icon/system/regular/plug.svg';
import XIcon from '@icon/system/regular/x.svg';
import {
  type CatalogApp,
  type Connector,
  useUpdateConnectorMutation,
} from '@queries/connectors';
import {
  type StdioServer,
  useSetTeammateStdioServerMutation,
} from '@queries/team-agents/stdio-servers';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button, ToggleSwitch } from '@ui';
import { type Accessor, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import {
  ConnectAction,
  type ConnectionState,
  StatusDot,
} from '../integration-ui';
import { IntegrationRow } from '../primitives';

/*
 * Rows of an agent teammate's Connections dialog: what it holds, an app to
 * connect from the catalog, and a local stdio server. Every change goes to
 * the teammate's own account (`account`), which only its inviter manages.
 */

function connectorIcon(connector: Connector): JSX.Element {
  return match(connector.target)
    .with({ type: 'app' }, (target) => (
      <ConnectedAppIcon appSlug={target.slug} class="size-5" />
    ))
    .with({ type: 'server' }, () => <PlugIcon />)
    .exhaustive();
}

function connectorDescription(connector: Connector): string | undefined {
  return match(connector.target)
    .with({ type: 'app' }, () => undefined)
    .with({ type: 'server' }, (target) => target.url)
    .exhaustive();
}

function connectorState(connector: Connector): ConnectionState {
  return match(connector.status)
    .with('connected', () => 'connected' as const)
    .with('disabled', () => 'disconnected' as const)
    .with('needsReauth', 'notConnected', () => 'attention' as const)
    .exhaustive();
}

function connectorStatusLabel(connector: Connector): string {
  return match(connector.status)
    .with('connected', () => t('teamAgents.connectionConnected'))
    .with('disabled', () => t('teamAgents.connectionOff'))
    .with('needsReauth', () => t('teamAgents.connectionNeedsReauth'))
    .with('notConnected', () => t('teamAgents.connectionNotConnected'))
    .exhaustive();
}

/**
 * One app or server the teammate holds, with its status: a switch while it
 * is connected or off, a sign-in while it needs one, and Remove.
 */
export function AgentConnectorRow(props: {
  agent: TeamAgent;
  connector: Connector;
  /** Where the embedded connect dialog mounts: the enclosing dialog. */
  container: Accessor<HTMLElement | undefined>;
  onRemove: () => void;
}) {
  const account = () => props.agent.userId;
  const name = () => props.connector.name;
  const update = useUpdateConnectorMutation();
  const { connect, busy } = createConnectAction({
    key: () => props.connector.key,
    name,
    account,
    container: props.container,
  });
  const switchable = () =>
    props.connector.status === 'connected' ||
    props.connector.status === 'disabled';
  const isServer = () => props.connector.target.type === 'server';

  const setEnabled = (enabled: boolean) =>
    update.mutate(
      { account: account(), key: props.connector.key, enabled },
      {
        onError: () =>
          toast.failure(
            t('teamAgents.connectionUpdateFailed', { name: name() })
          ),
      }
    );

  return (
    <IntegrationRow
      class="px-3 py-2.5"
      icon={connectorIcon(props.connector)}
      title={name()}
      description={connectorDescription(props.connector)}
      muted={props.connector.status === 'disabled'}
      status={
        <StatusDot
          state={connectorState(props.connector)}
          label={connectorStatusLabel(props.connector)}
        />
      }
    >
      <div class="flex items-center gap-2">
        <Show
          when={switchable()}
          fallback={
            <ConnectAction
              label={
                isServer()
                  ? t('teamAgents.signInTo')
                  : t('teamAgents.connectApp')
              }
              ariaLabel={
                isServer()
                  ? t('teamAgents.signInToNamed', { name: name() })
                  : t('teamAgents.connectAppNamed', { name: name() })
              }
              loading={busy()}
              onClick={() => fireAndForget(connect(), 'team-agent.connections')}
            />
          }
        >
          <ToggleSwitch
            size="md"
            aria-label={t('teamAgents.useConnection', {
              agent: props.agent.name,
              name: name(),
            })}
            checked={props.connector.status === 'connected'}
            disabled={update.isPending || busy()}
            onChange={setEnabled}
          />
        </Show>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          aria-label={t('teamAgents.removeConnection', { name: name() })}
          disabled={busy()}
          onClick={() => props.onRemove()}
        >
          <XIcon class="size-3.5 touch:size-5 shrink-0 pointer-events-none" />
        </Button>
      </div>
    </IntegrationRow>
  );
}

/** A catalog app the teammate doesn't hold yet; Connect signs in for it. */
export function AgentCatalogRow(props: {
  agent: TeamAgent;
  entry: CatalogApp;
  container: Accessor<HTMLElement | undefined>;
}) {
  const name = () => props.entry.name;
  const { connect, busy } = createConnectAction({
    key: () => props.entry.key,
    name,
    account: () => props.agent.userId,
    container: props.container,
    onConnected: () =>
      toast.success(
        t('teamAgents.connectedFor', { name: name(), agent: props.agent.name })
      ),
  });

  return (
    <IntegrationRow
      class="px-3 py-2"
      icon={
        <ConnectorIcon
          appSlug={props.entry.slug}
          iconUrl={props.entry.iconUrl}
          class="size-5"
        />
      }
      title={name()}
      description={props.entry.description ?? undefined}
    >
      <ConnectAction
        label={t('teamAgents.connectApp')}
        ariaLabel={t('teamAgents.connectAppNamed', { name: name() })}
        loading={busy()}
        onClick={() => fireAndForget(connect(), 'team-agent.connections')}
      />
    </IntegrationRow>
  );
}

/** One of the image's local stdio servers, with its on/off switch. */
export function AgentStdioServerRow(props: {
  agent: TeamAgent;
  server: StdioServer;
}) {
  const save = useSetTeammateStdioServerMutation();

  const setEnabled = (enabled: boolean) =>
    save.mutate(
      { userId: props.agent.userId, name: props.server.name, enabled },
      {
        onError: () =>
          toast.failure(
            t('teamAgents.localServerUpdateFailed', { name: props.server.name })
          ),
      }
    );

  return (
    <IntegrationRow
      class="px-3 py-2.5"
      title={props.server.name}
      description={props.server.description || undefined}
      muted={!props.server.enabled}
    >
      <ToggleSwitch
        size="md"
        aria-label={t('teamAgents.useLocalServer', {
          agent: props.agent.name,
          name: props.server.name,
        })}
        checked={props.server.enabled}
        disabled={save.isPending}
        onChange={setEnabled}
      />
    </IntegrationRow>
  );
}
