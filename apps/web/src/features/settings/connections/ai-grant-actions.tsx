import { t } from '@app/lib/i18n';
import type { JSX } from 'solid-js';
import { match } from 'ts-pattern';
import { ConnectAction } from '../integration-ui';
import {
  type ConnectionMenuItem,
  ConnectionRowActions,
} from './connection-more';
import type { CapabilityStatus } from './model';

export function AiGrantActions(props: {
  status: CapabilityStatus;
  /** Whether a connection is held, which a `not-connected` one may be. */
  held?: boolean;
  /** False when the catalog offers no way to connect: no Connect. */
  connectable?: boolean;
  /**
   * False when connecting a held connection again goes nowhere: no
   * Reconnect or Grant access, which could only fail.
   */
  reconnectable?: boolean;
  /** A connected app that needs more access: offer to grant it. */
  needsMoreAccess?: boolean;
  /**
   * The catalog asks for a new connection (a nudge): offer to reconnect,
   * which also grants any missing access.
   */
  reconnectOffered?: boolean;
  onConnect: () => void;
  onReconnect: () => void;
  onEnable: () => void;
  onDisable: () => void;
  onDisconnect: () => void;
  connectBusy?: boolean;
  authPending?: boolean;
  updatePending?: boolean;
  removePending?: boolean;
}): JSX.Element {
  const canReconnect = () => props.reconnectable !== false;
  const reconnectItems = (): ConnectionMenuItem[] =>
    canReconnect() ? [reconnectItem()] : [];
  const reconnectItem = (): ConnectionMenuItem => ({
    label: 'Reconnect',
    onSelect: props.onReconnect,
    disabled: props.authPending || props.connectBusy,
    icon: 'reconnect',
  });
  const disconnectItem = (): ConnectionMenuItem => ({
    label: 'Disconnect',
    danger: true,
    onSelect: props.onDisconnect,
    disabled: props.removePending,
    icon: 'disconnect',
  });

  const connectedPrimary = (): JSX.Element | undefined => {
    if (!canReconnect()) return undefined;
    if (props.reconnectOffered)
      return (
        <ConnectAction
          label={t('settingsIntegrations.reconnect')}
          onClick={props.onReconnect}
          disabled={props.authPending || props.connectBusy}
        />
      );
    if (props.needsMoreAccess)
      return (
        <ConnectAction
          label="Grant access"
          onClick={props.onReconnect}
          disabled={props.authPending || props.connectBusy}
        />
      );
    return undefined;
  };

  return (
    <>
      {match(props.status)
        .with('not-connected', () => (
          <ConnectionRowActions
            primary={
              props.connectable === false ? undefined : (
                <ConnectAction
                  label="Connect"
                  onClick={props.onConnect}
                  loading={props.connectBusy}
                />
              )
            }
            items={props.held ? [disconnectItem()] : []}
          />
        ))
        .with('action-required', () => (
          <ConnectionRowActions
            primary={
              canReconnect() ? (
                <ConnectAction
                  label="Reconnect"
                  onClick={props.onReconnect}
                  disabled={props.authPending || props.connectBusy}
                />
              ) : undefined
            }
            items={[...reconnectItems(), disconnectItem()]}
          />
        ))
        .with('connected', () => (
          <ConnectionRowActions
            primary={connectedPrimary()}
            items={[
              {
                label: 'Disable',
                onSelect: props.onDisable,
                disabled: props.updatePending,
                icon: 'disable',
              },
              ...reconnectItems(),
              disconnectItem(),
            ]}
          />
        ))
        .with('off', () => (
          <ConnectionRowActions
            primary={
              <ConnectAction
                label="Enable"
                variant="neutral"
                onClick={props.onEnable}
                disabled={props.updatePending}
              />
            }
            items={[...reconnectItems(), disconnectItem()]}
          />
        ))
        .exhaustive()}
    </>
  );
}
