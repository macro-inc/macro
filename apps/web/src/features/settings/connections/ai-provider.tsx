import { t } from '@app/lib/i18n';
import {
  githubPullRequestOpenTarget,
  parseGithubPullRequestOpenTarget,
  setGithubPullRequestOpenTarget,
} from '@app/preferences/github-pull-request-open';
import { toast } from '@core/component/Toast/Toast';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  appConnectorKey,
  useRemoveConnectorMutation,
  useUpdateConnectorMutation,
} from '@queries/connectors';
import { Skeleton } from '@ui/components/Skeleton';
import { createSignal, Show, Suspense } from 'solid-js';
import { match } from 'ts-pattern';
import { SettingsSelect } from '../components/settings-select';
import { type ConnectionState, StatusDot } from '../integration-ui';
import {
  IntegrationRow,
  SettingsCard,
  SettingsPage,
  SettingsRow,
  SettingsSection,
} from '../primitives';
import { AiGrantActions } from './ai-grant-actions';
import {
  confirmThirdPartyConnect,
  SourceNotice,
  sourceName,
} from './connection-source';
import {
  type DisconnectConfirm,
  DisconnectConfirmDialog,
} from './disconnect-confirm';
import { useFeaturedOffer } from './featured-offer';
import {
  type CapabilityStatus,
  type ConnectionsModel,
  CURATED_AI,
  type CuratedAiProvider,
  capabilityFor,
} from './model';
import { reconnectAsked } from './notices';
import { providerIcon } from './provider-meta';
import { RowNotices } from './row-notices';
import { SlackChannelImportCard } from './slack-channel-import/SlackChannelImportCard';
import { useConnectionsView } from './view-state';

function statusIndicator(status: CapabilityStatus): {
  state: ConnectionState;
  label: string;
} {
  return match(status)
    .with('connected', () => ({
      state: 'connected' as const,
      label: t('settingsIntegrations.statusConnected'),
    }))
    .with('off', () => ({
      state: 'disconnected' as const,
      label: t('settingsIntegrations.statusDisabled'),
    }))
    .with('action-required', () => ({
      state: 'attention' as const,
      label: t('settingsIntegrations.statusNeedsReconnecting'),
    }))
    .with('not-connected', () => ({
      state: 'disconnected' as const,
      label: t('settingsIntegrations.statusNotConnected'),
    }))
    .exhaustive();
}

/** One featured app's agent tools: its status and what can be done with it. */
export function AiProviderPage(props: {
  model: ConnectionsModel;
  provider: CuratedAiProvider;
}) {
  const view = useConnectionsView();
  const copy = CURATED_AI[props.provider];
  const key = appConnectorKey(props.provider);
  const row = () => capabilityFor(props.model, props.provider);
  const status = () => row()?.status ?? 'not-connected';
  const indicator = () => statusIndicator(status());
  const offer = useFeaturedOffer(props.provider);
  // Before connecting, the catalog decides whether the app can be connected
  // and what it says about it.
  const notHeld = () => status() === 'not-connected';
  const connectable = () => !notHeld() || offer().connectable;
  // A held connection can be connected again only where the server says a
  // new connection goes somewhere; otherwise Reconnect would only fail.
  const reconnectable = () => row()?.connectable ?? true;
  const notices = () => (notHeld() ? offer().notices : (row()?.notices ?? []));
  // Who serves the held connection; before connecting, who connecting it
  // would go through, as the catalog says.
  const source = () => row()?.source ?? offer().source;
  // The connection's own name, when it says more than the app's, and who
  // serves it.
  const facts = () => {
    const account = row()?.account;
    const served = source();
    const parts = [
      account && account !== copy.title ? account : undefined,
      served
        ? t('settingsIntegrations.servedBy', { source: sourceName(served) })
        : undefined,
    ].filter((part): part is string => part !== undefined);
    return parts.length > 0 ? parts.join(' · ') : undefined;
  };
  const update = useUpdateConnectorMutation();
  const remove = useRemoveConnectorMutation();
  const { connect, busy } = createConnectAction({
    key: () => key,
    name: () => copy.title,
    onConnected: () =>
      toast.success(
        t('settingsIntegrations.connectedToast', { name: copy.title })
      ),
  });

  const [disconnect, setDisconnect] = createSignal<DisconnectConfirm | null>(
    null
  );

  const setEnabled = (enabled: boolean) =>
    update.mutate(
      { key, enabled },
      {
        onError: () =>
          toast.failure(t('settingsIntegrations.updateConnectorFailed')),
      }
    );

  const askDisconnect = () =>
    setDisconnect({
      title: t('settingsIntegrations.disconnectTitle'),
      // GitHub's connection is the account link, which other features use.
      body:
        props.provider === 'github'
          ? t('settingsIntegrations.disconnectGithubBody')
          : t('settingsIntegrations.disconnectBody', { app: copy.title }),
      onConfirm: () =>
        remove.mutate(
          { key },
          {
            onError: () =>
              toast.failure(t('settingsIntegrations.disconnectFailed')),
          }
        ),
    });

  const startConnect = () => fireAndForget(connect(), 'connections-settings');
  // A first connect says who would serve it before anything is connected.
  async function connectAfterNotice() {
    const goOn = await confirmThirdPartyConnect(source(), { app: copy.title });
    if (goOn) await connect();
  }
  const startFirstConnect = () =>
    fireAndForget(connectAfterNotice(), 'connections-settings');

  return (
    <SettingsPage
      title={copy.title}
      icon={providerIcon(props.provider)}
      description={copy.outcome}
      onBack={view.closeProvider}
      backLabel="Integrations"
    >
      <SettingsSection title="Macro AI">
        <SettingsCard>
          <IntegrationRow
            icon={providerIcon(props.provider)}
            title={copy.title}
            status={
              <StatusDot state={indicator().state} label={indicator().label} />
            }
            description={
              (notHeld() ? offer().statusLabel : undefined) ?? indicator().label
            }
            facts={facts()}
            notices={<RowNotices notices={notices()} app={copy.title} />}
            muted={status() === 'off' || !connectable()}
          >
            <AiGrantActions
              status={status()}
              held={row() !== undefined}
              connectable={connectable()}
              reconnectable={reconnectable()}
              needsMoreAccess={row()?.needsMoreAccess ?? false}
              reconnectOffered={reconnectAsked(row()?.notices ?? [])}
              onConnect={startFirstConnect}
              onReconnect={startConnect}
              onEnable={() => setEnabled(true)}
              onDisable={() => setEnabled(false)}
              onDisconnect={askDisconnect}
              connectBusy={busy()}
              updatePending={update.isPending}
              removePending={remove.isPending}
            />
          </IntegrationRow>
          <Show when={source()}>
            {(served) => (
              <SourceNotice
                source={served()}
                subject={{ app: copy.title }}
                class="mx-4 mb-3"
              />
            )}
          </Show>
        </SettingsCard>
      </SettingsSection>
      <Show when={props.provider === 'github'}>
        <GithubPullRequestOpenSetting />
      </Show>
      <Show
        when={
          props.provider === 'slack' &&
          row()?.status === 'connected' &&
          row()?.importAvailable
        }
      >
        <Suspense
          fallback={
            <Skeleton.Root label="Loading Slack channels">
              <Skeleton.Box radius="xl" class="h-40 w-full" />
            </Skeleton.Root>
          }
        >
          <SlackChannelImportCard />
        </Suspense>
      </Show>
      <DisconnectConfirmDialog
        request={disconnect()}
        onClose={() => setDisconnect(null)}
      />
    </SettingsPage>
  );
}

/**
 * Per-device preference for whether clicking a GitHub pull request opens
 * Macro's native PR view or goes straight to github.com.
 */
export function GithubPullRequestOpenSetting() {
  return (
    <SettingsSection
      title={t('settingsIntegrations.githubPullRequests')}
      target="When clicking a GitHub pull request"
    >
      <SettingsCard>
        <SettingsRow
          stackOnNarrow
          label={t('settingsIntegrations.githubPullRequestClick')}
          description={t(
            'settingsIntegrations.githubPullRequestClickDescription'
          )}
        >
          <SettingsSelect
            label={t('settingsIntegrations.githubPullRequestClick')}
            class="w-full @[460px]:w-auto @[460px]:min-w-48"
            options={[
              {
                id: 'macro',
                name: t('settingsIntegrations.githubPullRequestOpenInMacro'),
              },
              {
                id: 'github',
                name: t('settingsIntegrations.githubPullRequestOpenOnGithub'),
              },
            ]}
            value={githubPullRequestOpenTarget()}
            onChange={(id) =>
              setGithubPullRequestOpenTarget(
                parseGithubPullRequestOpenTarget(id)
              )
            }
          />
        </SettingsRow>
      </SettingsCard>
    </SettingsSection>
  );
}
