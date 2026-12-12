import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { ConnectedAppIcon } from '@core/connectors/ConnectedAppIcon';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import KeyIcon from '@icon/system/regular/key.svg';
import PlugIcon from '@icon/system/regular/plug.svg';
import {
  useRemoveConnectorMutation,
  useUpdateConnectorMutation,
} from '@queries/connectors';
import { Button, Dialog, Panel, SecretInput } from '@ui';
import { createSignal, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { ConnectAction } from '../integration-ui';
import {
  type ConnectionMenuItem,
  ConnectionRowActions,
} from './connection-more';
import { confirmThirdPartyConnect } from './connection-source';
import {
  type DisconnectConfirm,
  DisconnectConfirmDialog,
} from './disconnect-confirm';
import {
  type IntegrationKind,
  IntegrationListRow,
  type IntegrationStatus,
  surfaceKinds,
} from './integrations-list';
import type { Leftover } from './model';
import { mustReconnect, reconnectAsked } from './notices';
import { RowNotices } from './row-notices';
import {
  buildApiKeyAuthInput,
  serverDescription,
  serverErrorMessage,
} from './server-auth';

const AGENT_APP_DESCRIPTION =
  'Agents can use this app when you ask them to. Nothing is copied into Macro.';

/** The badges for a connected app: what its connection provides. */
export function leftoverAppKinds(surfaces: {
  mcp: boolean;
  api: boolean;
}): IntegrationKind[] {
  return surfaceKinds(surfaces);
}

/**
 * A connection that no longer works and can't be made again: the server
 * asks for a reconnect but nothing takes new connections to the app. Only
 * removing it is left.
 */
export function leftoverUnusable(leftover: Leftover): boolean {
  return (
    leftover.kind === 'app' &&
    !leftover.connectable &&
    mustReconnect(leftover.notices)
  );
}

export function LeftoverRow(props: {
  leftover: Leftover;
  /** The catalog's description of a connected app, when it has one. */
  description?: string;
}) {
  const [disconnect, setDisconnect] = createSignal<DisconnectConfirm | null>(
    null
  );
  const [renaming, setRenaming] = createSignal(false);
  const [nameDraft, setNameDraft] = createSignal('');
  const [editingApiKey, setEditingApiKey] = createSignal(false);
  const [apiKeyDraft, setApiKeyDraft] = createSignal('');
  const [headerNameDraft, setHeaderNameDraft] = createSignal('');
  const [showCustomHeader, setShowCustomHeader] = createSignal(false);
  const update = useUpdateConnectorMutation();
  const removal = useRemoveConnectorMutation();
  const { connect, busy: connectBusy } = createConnectAction({
    key: () => props.leftover.key,
    name: () => props.leftover.title,
  });

  const busy = () => update.isPending || removal.isPending || connectBusy();
  const updateFailed = () =>
    props.leftover.kind === 'server'
      ? t('settingsIntegrations.updateServerFailed')
      : t('settingsIntegrations.updateConnectorFailed');

  const setEnabled = (enabled: boolean) =>
    update.mutate(
      { key: props.leftover.key, enabled },
      { onError: () => toast.failure(updateFailed()) }
    );

  const remove = (connected: boolean) =>
    removal.mutate(
      { key: props.leftover.key },
      {
        onError: () =>
          toast.failure(
            connected
              ? t('settingsIntegrations.disconnectFailed')
              : t('settingsIntegrations.removeFailed')
          ),
      }
    );

  const startConnect = () => fireAndForget(connect(), 'connections-settings');

  // Who would serve it is said before a first connect; reconnecting what
  // the user already holds needs no second notice.
  async function connectAfterNotice() {
    const goOn = await confirmThirdPartyConnect(props.leftover.source, {
      app: props.leftover.title,
    });
    if (goOn) await connect();
  }
  const startFirstConnect = () =>
    fireAndForget(connectAfterNotice(), 'connections-settings');

  const provider = () => ({
    source: props.leftover.source,
    subject: {
      app: props.leftover.title,
      host: props.leftover.kind === 'server' ? props.leftover.host : undefined,
    },
  });

  const askRemove = (connected: boolean) =>
    setDisconnect({
      title: connected
        ? t('settingsIntegrations.disconnectTitle')
        : t('settingsIntegrations.removeTitle'),
      body: connected
        ? t('settingsIntegrations.disconnectBody', {
            app: props.leftover.title,
          })
        : t('settingsIntegrations.removeBody', { app: props.leftover.title }),
      confirmLabel: connected
        ? t('settingsIntegrations.disconnectConfirm')
        : t('settingsIntegrations.removeConfirm'),
      onConfirm: () => remove(connected),
    });

  const openRename = () => {
    setNameDraft(props.leftover.title);
    setRenaming(true);
  };

  const saveRename = () => {
    const name = nameDraft().trim();
    if (!name) return;
    update.mutate(
      { key: props.leftover.key, name },
      {
        onSuccess: () => setRenaming(false),
        onError: () =>
          toast.failure(t('settingsIntegrations.updateServerFailed')),
      }
    );
  };

  const serverAuth = () =>
    props.leftover.kind === 'server' ? props.leftover.auth : undefined;
  const isApiKeyServer = () => serverAuth()?.type === 'apiKey';

  const openApiKeyDialog = () => {
    const current = serverAuth();
    const existingHeader =
      current?.type === 'apiKey' ? (current.headerName ?? '') : '';
    setApiKeyDraft('');
    setHeaderNameDraft(existingHeader);
    setShowCustomHeader(existingHeader.length > 0);
    setEditingApiKey(true);
  };

  const closeApiKeyDialog = () => {
    setApiKeyDraft('');
    setHeaderNameDraft('');
    setShowCustomHeader(false);
    setEditingApiKey(false);
  };

  const saveApiKey = () => {
    if (update.isPending || !apiKeyDraft().trim()) return;
    update.mutate(
      {
        key: props.leftover.key,
        auth: buildApiKeyAuthInput(apiKeyDraft(), headerNameDraft()),
      },
      {
        onSuccess: () => {
          closeApiKeyDialog();
          toast.success(t('settingsIntegrations.apiKeyUpdated'));
        },
        onError: (error) =>
          toast.failure(
            serverErrorMessage(
              error,
              t('settingsIntegrations.updateApiKeyFailed')
            )
          ),
      }
    );
  };

  const apiKeyItem = (): ConnectionMenuItem => ({
    label: isApiKeyServer() ? 'Update API key' : 'Set API key',
    onSelect: openApiKeyDialog,
    disabled: busy(),
    icon: 'key',
  });

  const disconnectItem = (connected = true): ConnectionMenuItem => ({
    label: connected ? 'Disconnect' : 'Remove',
    onSelect: () => askRemove(connected),
    disabled: busy(),
    danger: true,
    icon: 'disconnect',
  });

  // Only a server added by URL is named by the user.
  const renameItem = (): ConnectionMenuItem => ({
    label: 'Rename',
    onSelect: openRename,
    disabled: busy(),
    icon: 'rename',
  });

  // The server says whether connecting the app again goes anywhere; a
  // server added by URL can always be signed in to again.
  const reconnectable = () =>
    props.leftover.kind === 'app' ? props.leftover.connectable : true;

  const reconnectItems = (): ConnectionMenuItem[] =>
    reconnectable() ? [reconnectItem()] : [];

  const reconnectItem = (): ConnectionMenuItem => ({
    label: 'Reconnect',
    icon: 'reconnect',
    onSelect: startConnect,
    disabled: busy(),
  });

  // A server added by URL can count as connected without a sign-in, so its
  // sign-in stays in reach in every state: on the row while it is not
  // connected, in the menu otherwise.
  // A server needs reauth when its grant is dead: a sign-in that never
  // finished, or an expired token with no refresh. Either way, sign in.
  const signInAction = () => (
    <ConnectAction
      label="Sign in"
      ariaLabel={`Sign in to ${props.leftover.title}`}
      onClick={startConnect}
      loading={connectBusy()}
      disabled={busy()}
    />
  );

  const signInItem = (): ConnectionMenuItem => ({
    label: 'Sign in',
    icon: 'reconnect',
    onSelect: startConnect,
    disabled: busy(),
  });

  const serverActions = (): JSX.Element =>
    match(props.leftover.status)
      .with('not-connected', 'action-required', () => (
        <ConnectionRowActions
          primary={signInAction()}
          items={[
            renameItem(),
            apiKeyItem(),
            // A server never signed in to holds nothing to disconnect.
            disconnectItem(props.leftover.status === 'action-required'),
          ]}
        />
      ))
      .with('connected', () => (
        <ConnectionRowActions
          items={[
            {
              label: 'Disable',
              onSelect: () => setEnabled(false),
              disabled: busy(),
              icon: 'disable',
            },
            renameItem(),
            apiKeyItem(),
            ...(isApiKeyServer() ? [] : [signInItem()]),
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
              onClick={() => setEnabled(true)}
              disabled={busy()}
            />
          }
          items={[
            renameItem(),
            apiKeyItem(),
            ...(isApiKeyServer() ? [] : [signInItem()]),
            disconnectItem(),
          ]}
        />
      ))
      .exhaustive();

  const appActions = (): JSX.Element =>
    leftoverUnusable(props.leftover)
      ? unavailableAppActions()
      : availableAppActions();

  // Nothing on a connection that can't be made again works except letting
  // it go.
  const unavailableAppActions = (): JSX.Element => (
    <ConnectionRowActions items={[disconnectItem()]} />
  );

  // The catalog asks this connection to be made again: connecting runs the
  // normal flow, which the server sends to how the app is served now.
  const reconnectAction = (): JSX.Element => (
    <ConnectAction
      label={t('settingsIntegrations.reconnect')}
      ariaLabel={t('settingsIntegrations.reconnectNamed', {
        app: props.leftover.title,
      })}
      onClick={startConnect}
      loading={connectBusy()}
      disabled={busy()}
    />
  );

  const connectedAppPrimary = (): JSX.Element | undefined => {
    if (reconnectAsked(props.leftover.notices))
      return reconnectable() ? reconnectAction() : undefined;
    if (props.leftover.kind === 'app' && props.leftover.needsMoreAccess)
      return (
        <ConnectAction
          label="Grant access"
          onClick={startConnect}
          disabled={busy()}
        />
      );
    return undefined;
  };

  const availableAppActions = (): JSX.Element =>
    match(props.leftover.status)
      .with('not-connected', 'action-required', () => (
        <ConnectionRowActions
          primary={
            mustReconnect(props.leftover.notices) ? (
              reconnectable() ? (
                reconnectAction()
              ) : undefined
            ) : (
              <ConnectAction
                label="Connect"
                onClick={
                  props.leftover.status === 'not-connected'
                    ? startFirstConnect
                    : startConnect
                }
                disabled={busy()}
              />
            )
          }
          items={[disconnectItem()]}
        />
      ))
      .with('connected', () => (
        <ConnectionRowActions
          primary={connectedAppPrimary()}
          items={[
            {
              label: 'Disable',
              onSelect: () => setEnabled(false),
              disabled: busy(),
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
              onClick={() => setEnabled(true)}
              disabled={busy()}
            />
          }
          items={[...reconnectItems(), disconnectItem()]}
        />
      ))
      .exhaustive();

  const actions = (): JSX.Element =>
    props.leftover.kind === 'server' ? serverActions() : appActions();

  const status = (): IntegrationStatus =>
    match(props.leftover.status)
      .with('connected', () => 'connected' as const)
      .with('off', () => 'disconnected' as const)
      .with('action-required', 'not-connected', () => 'attention' as const)
      .exhaustive();

  const statusLabel = () =>
    match(props.leftover.status)
      .with('not-connected', () => t('settingsIntegrations.statusNotConnected'))
      .with('action-required', () =>
        props.leftover.kind === 'server'
          ? t('settingsIntegrations.statusSignInRequired')
          : t('settingsIntegrations.statusReconnectRequired')
      )
      .with('connected', () =>
        props.leftover.kind === 'app' && props.leftover.needsMoreAccess
          ? t('settingsIntegrations.statusMoreAccessNeeded')
          : undefined
      )
      .otherwise(() => undefined);

  const row = (): JSX.Element =>
    match(props.leftover)
      .with({ kind: 'server' }, (item) => (
        <IntegrationListRow
          icon={<PlugIcon />}
          name={item.title}
          kind="mcp"
          description={serverDescription(item.subtitle, item.auth)}
          status={status()}
          statusLabel={statusLabel()}
          notices={<RowNotices notices={item.notices} app={item.title} />}
          provider={provider()}
          muted={status() === 'disconnected'}
        >
          {actions()}
        </IntegrationListRow>
      ))
      .with({ kind: 'app' }, (item) => (
        <IntegrationListRow
          icon={<ConnectedAppIcon appSlug={item.appSlug} class="size-5" />}
          name={item.title}
          kind={leftoverAppKinds(item.surfaces)}
          description={props.description ?? AGENT_APP_DESCRIPTION}
          status={leftoverUnusable(item) ? 'available' : status()}
          statusLabel={
            leftoverUnusable(item)
              ? t('settingsIntegrations.statusUnavailable')
              : statusLabel()
          }
          notices={
            <RowNotices
              notices={
                // It can't be connected again, so say that, not "reconnect".
                leftoverUnusable(item)
                  ? [{ kind: 'unavailable' }]
                  : item.notices
              }
              app={item.title}
            />
          }
          provider={provider()}
          muted={leftoverUnusable(item) || status() === 'disconnected'}
        >
          {actions()}
        </IntegrationListRow>
      ))
      .exhaustive();

  return (
    <>
      {row()}
      <DisconnectConfirmDialog
        request={disconnect()}
        onClose={() => setDisconnect(null)}
      />
      <Dialog
        open={renaming()}
        onOpenChange={(open) => !open && setRenaming(false)}
        position="center"
        visibleScrim
        class="w-100 max-w-[calc(100vw-2rem)]"
      >
        <Panel depth={2} class="rounded-xl">
          <Panel.Header class="px-6">
            <span class="text-ink text-sm font-semibold">Rename</span>
          </Panel.Header>
          <Panel.Body class="p-6 flex flex-col gap-5">
            <label class="flex flex-col gap-1.5">
              <span class="text-xs text-ink-muted">Name</span>
              <input
                type="text"
                class="settings-input w-full"
                value={nameDraft()}
                onInput={(e) => setNameDraft(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') saveRename();
                  if (e.key === 'Escape') setRenaming(false);
                }}
              />
            </label>
            <div class="flex justify-end gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setRenaming(false)}
              >
                Cancel
              </Button>
              <Button
                variant="secondary"
                size="sm"
                disabled={!nameDraft().trim() || update.isPending}
                onClick={saveRename}
              >
                {update.isPending ? 'Saving...' : 'Save'}
              </Button>
            </div>
          </Panel.Body>
        </Panel>
      </Dialog>
      <Dialog
        open={editingApiKey()}
        onOpenChange={(open) => {
          if (!open) closeApiKeyDialog();
        }}
        position="center"
        visibleScrim
        class="w-100 max-w-[calc(100vw-2rem)]"
      >
        <Panel depth={2} class="rounded-xl">
          <Panel.Header class="p-6">
            <span class="text-ink text-sm font-semibold">
              {isApiKeyServer() ? 'Update API key' : 'Set API key'}
            </span>
          </Panel.Header>
          <Panel.Body class="p-6 flex flex-col gap-5">
            <div class="flex flex-col gap-3">
              <p class="text-xs text-ink-muted">
                {isApiKeyServer()
                  ? `Enter a new API key for ${props.leftover.title}. Existing keys are never shown.`
                  : `Authenticate ${props.leftover.title} with a static API key instead of OAuth.`}
              </p>
              <label class="flex flex-col gap-1.5">
                <span class="text-xs text-ink-muted">API Key</span>
                <SecretInput
                  autocomplete="new-password"
                  icon={<KeyIcon class="size-3.5" />}
                  saved={isApiKeyServer()}
                  placeholder={isApiKeyServer() ? undefined : 'sk_...'}
                  value={apiKeyDraft()}
                  onValueChange={setApiKeyDraft}
                  onSubmit={saveApiKey}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') closeApiKeyDialog();
                  }}
                />
              </label>
              <button
                type="button"
                class="self-start flex items-center gap-1 text-xs text-ink-muted hover:text-ink transition-colors"
                aria-expanded={showCustomHeader()}
                onClick={() => setShowCustomHeader((v) => !v)}
              >
                <Show
                  when={showCustomHeader()}
                  fallback={<CaretRightIcon class="size-3 shrink-0" />}
                >
                  <CaretDownIcon class="size-3 shrink-0" />
                </Show>
                Custom header (optional)
              </button>
              <Show when={showCustomHeader()}>
                <label class="flex flex-col gap-1.5">
                  <span class="text-xs text-ink-muted">Header name</span>
                  <input
                    type="text"
                    class="settings-input w-full font-mono text-xs"
                    placeholder="X-API-Key"
                    spellcheck={false}
                    autocapitalize="off"
                    autocorrect="off"
                    value={headerNameDraft()}
                    onInput={(e) => setHeaderNameDraft(e.currentTarget.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') saveApiKey();
                      if (e.key === 'Escape') closeApiKeyDialog();
                    }}
                  />
                  <span class="text-xs text-ink-muted">
                    Leave blank to send{' '}
                    <code class="font-mono">Authorization: Bearer</code>.
                  </span>
                </label>
              </Show>
            </div>
            <div class="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={closeApiKeyDialog}>
                Cancel
              </Button>
              <Button
                variant="primary"
                size="sm"
                disabled={!apiKeyDraft().trim() || update.isPending}
                onClick={saveApiKey}
              >
                {update.isPending ? 'Saving...' : 'Save'}
              </Button>
            </div>
          </Panel.Body>
        </Panel>
      </Dialog>
    </>
  );
}
