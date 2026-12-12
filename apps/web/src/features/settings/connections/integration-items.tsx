import { SlackImport } from '@app/features/slack-import/slack-import';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { ConnectorIcon } from '@core/connectors/ConnectorIcon';
import { createConnectAction } from '@core/connectors/connect-action';
import { ENABLE_EMAIL } from '@core/constant/featureFlags';
import { useEmailLinks } from '@core/email-link';
import { fireAndForget } from '@core/util/fireAndForget';
import { openExternalUrl } from '@core/util/url';
import ClaudeIcon from '@icon/claude-color.svg';
import GmailIcon from '@icon/gmail-color.svg';
import OutlookIcon from '@icon/outlook-color.svg';
import DesktopIcon from '@icon/system/regular/desktop.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg?component-solid';
import {
  useImapAvailable,
  useOutlookAvailable,
} from '@queries/auth/outlook-link';
import {
  GITHUB_CONNECTOR_KEY,
  useRemoveConnectorMutation,
} from '@queries/connectors';
import { useUserTeamsQuery } from '@queries/team/teams';
import type { Team as TeamSummary } from '@service-auth/generated/schemas/team';
import type { Link as EmailLink } from '@service-email/generated/schemas/link';
import { SyncStatus } from '@service-email/generated/schemas/syncStatus';
import { type Accessor, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import {
  GRANOLA_APP_SLUG,
  GRANOLA_ICON_URL,
} from '../../granola-connect/core/granola';
import { createGranolaConnection } from '../../granola-connect/primitives/create-granola-connection';
import { useConnectInbox } from '../Email';
import { GITHUB_APP_INSTALL_URL, useGithubAccountLink } from '../GitHub';
import { ConnectAction } from '../integration-ui';
import { useTeamViewer } from '../Team';
import { ConnectionRowActions } from './connection-more';
import { confirmThirdPartyConnect } from './connection-source';
import { useFeaturedOffer } from './featured-offer';
import { ImportAction } from './import-action';
import {
  type IntegrationItem,
  type IntegrationKind,
  type IntegrationStatus,
  surfaceKinds,
} from './integrations-list';
import {
  type Capability,
  type CapabilityStatus,
  type ConnectionsModel,
  CURATED_AI,
  type CuratedAiProvider,
  capabilityFor,
} from './model';
import { providerIcon } from './provider-meta';
import { RowNotices } from './row-notices';
import { useConnectionsView } from './view-state';

export type IntegrationItemHosts = {
  onOpenEmailSettings: () => void;
  onOpenMacroMcp: () => void;
  /** Absent when the Runtimes page is unavailable. */
  onOpenLocalAgents?: () => void;
};

function integrationStatus(status: CapabilityStatus): IntegrationStatus {
  return match(status)
    .with('connected', () => 'connected' as const)
    .with('off', () => 'disconnected' as const)
    .with('action-required', () => 'attention' as const)
    .with('not-connected', () => 'available' as const)
    .exhaustive();
}

function agentToolStatus(
  model: Accessor<ConnectionsModel>,
  provider: CuratedAiProvider
): IntegrationStatus {
  return integrationStatus(
    capabilityFor(model(), provider)?.status ?? 'not-connected'
  );
}

function connectLabel(provider: EmailLink['provider']): string {
  return match(provider)
    .with('GMAIL', () => t('settingsIntegrations.connectGmailNamed'))
    .with('OUTLOOK', () => t('settingsIntegrations.connectOutlookNamed'))
    .with('IMAP', () => t('settingsIntegrations.connectImapNamed'))
    .exhaustive();
}

function emailItem(
  provider: EmailLink['provider'],
  links: Accessor<EmailLink[]>,
  actions: IntegrationItem['Actions']
): IntegrationItem {
  const details = {
    GMAIL: {
      id: 'gmail',
      name: 'Gmail',
      icon: <GmailIcon />,
      description: () => t('settingsIntegrations.gmailDescription'),
    },
    OUTLOOK: {
      id: 'outlook',
      name: 'Outlook',
      icon: <OutlookIcon />,
      description: () => t('settingsIntegrations.outlookDescription'),
    },
    IMAP: {
      id: 'imap',
      name: 'IMAP / SMTP',
      icon: <EnvelopeIcon />,
      description: () => t('settingsIntegrations.imapDescription'),
    },
  }[provider];
  return {
    id: details.id,
    name: details.name,
    // Macro syncs mail itself.
    source: 'macro',
    icon: details.icon,
    get description() {
      if (links().length > 0)
        return links()
          .map((link) => link.email_address)
          .join(', ');
      return details.description();
    },
    get status() {
      if (
        links().some(
          (link) =>
            link.needs_reauth ||
            link.sync_status === SyncStatus.MAILBOX_UNAVAILABLE
        )
      )
        return 'attention';
      return links().length > 0 ? 'connected' : 'available';
    },
    get statusLabel() {
      const count = links().length;
      return count > 1
        ? t('settingsIntegrations.accountCount', { count })
        : undefined;
    },
    Actions: actions,
  };
}

/**
 * Gmail and Outlook, one row per provider; accounts are managed in Email
 * settings. Outlook shows when the server offers it to this user, or to manage
 * Outlook inboxes already connected.
 */
export function useEmailItems(
  hosts: IntegrationItemHosts
): Accessor<IntegrationItem[]> {
  const { query } = useEmailLinks();
  const connectInbox = useConnectInbox();
  const outlookOffered = useOutlookAvailable();
  const imapOffered = useImapAvailable();
  const links = () => (query.isSuccess ? query.data.links : []);
  const linksFor = (provider: EmailLink['provider']) =>
    links().filter((link) => link.provider === provider);
  const actionsFor = (provider: EmailLink['provider']) => () => (
    <>
      <Show
        when={
          provider === 'GMAIL' ||
          (provider === 'OUTLOOK' && outlookOffered()) ||
          (provider === 'IMAP' && imapOffered())
        }
      >
        <ConnectAction
          label={
            linksFor(provider).length > 0
              ? t('settingsIntegrations.addAccount')
              : t('settingsIntegrations.connect')
          }
          ariaLabel={connectLabel(provider)}
          onClick={() => connectInbox(provider)}
        />
      </Show>
      <Show when={linksFor(provider).length > 0}>
        <ConnectAction
          label="Manage"
          variant="neutral"
          onClick={hosts.onOpenEmailSettings}
        />
      </Show>
    </>
  );
  if (!ENABLE_EMAIL) return () => [];
  const gmail = emailItem(
    'GMAIL',
    () => linksFor('GMAIL'),
    actionsFor('GMAIL')
  );
  const outlook = emailItem(
    'OUTLOOK',
    () => linksFor('OUTLOOK'),
    actionsFor('OUTLOOK')
  );
  const imap = emailItem('IMAP', () => linksFor('IMAP'), actionsFor('IMAP'));
  return () => {
    const items = [gmail];
    if (outlookOffered() || linksFor('OUTLOOK').length) items.push(outlook);
    if (imapOffered() || linksFor('IMAP').length) items.push(imap);
    return items;
  };
}

/**
 * One GitHub row for the account link (pull requests, reviews, repositories)
 * and the agent tools, which are managed from its menu. Whether GitHub is
 * connected is the connectors list's answer. The link supplies only the
 * username and the GitHub App setup.
 */
export function useGithubItem(
  model: Accessor<ConnectionsModel>
): IntegrationItem {
  const link = useGithubAccountLink();
  const view = useConnectionsView();
  const remove = useRemoveConnectorMutation();
  const capability = () => capabilityFor(model(), 'github');
  const status = () => agentToolStatus(model, 'github');
  const offer = useFeaturedOffer('github');
  // Before connecting, the catalog decides whether GitHub can be connected.
  const notHeld = () => status() === 'available';
  const connectable = () => !notHeld() || offer().connectable;
  const { connect, busy } = createConnectAction({
    key: () => GITHUB_CONNECTOR_KEY,
    name: () => 'GitHub',
  });
  const startConnect = () => fireAndForget(connect(), 'github-settings');
  const disconnect = () =>
    remove.mutate(
      { key: GITHUB_CONNECTOR_KEY },
      {
        onError: () =>
          toast.failure(t('settingsIntegrations.disconnectGithubFailed')),
      }
    );

  function Actions() {
    return (
      <Switch
        fallback={
          <ConnectionRowActions
            primary={
              <Show when={connectable()}>
                <ConnectAction
                  label="Connect"
                  ariaLabel="Connect GitHub"
                  onClick={startConnect}
                  loading={busy()}
                />
              </Show>
            }
            items={[
              {
                label: 'Settings',
                icon: 'settings',
                onSelect: () => view.openProvider('github'),
              },
            ]}
          />
        }
      >
        <Match
          when={
            capability()?.status === 'connected' ||
            capability()?.status === 'off'
          }
        >
          <ConnectionRowActions
            primary={
              <ConnectAction
                label="Manage"
                variant="neutral"
                ariaLabel="Manage GitHub"
                onClick={() => view.openProvider('github')}
              />
            }
            items={[
              ...(link.linked()
                ? [
                    {
                      label: 'Configure GitHub App',
                      icon: 'external' as const,
                      onSelect: () => openExternalUrl(GITHUB_APP_INSTALL_URL),
                    },
                  ]
                : []),
              {
                label: 'Disconnect',
                icon: 'disconnect',
                danger: true,
                disabled: remove.isPending,
                onSelect: disconnect,
              },
            ]}
          />
        </Match>
        <Match when={capability()?.status === 'action-required'}>
          {/* Disconnect stays here: reconnecting as a different GitHub
              account is refused until the dead link is removed. */}
          <ConnectionRowActions
            primary={
              <ConnectAction
                label="Reconnect"
                ariaLabel="Reconnect GitHub"
                onClick={startConnect}
                loading={busy()}
              />
            }
            items={[
              {
                label: 'Settings',
                icon: 'settings',
                onSelect: () => view.openProvider('github'),
              },
              {
                label: 'Disconnect',
                icon: 'disconnect',
                danger: true,
                disabled: remove.isPending,
                onSelect: disconnect,
              },
            ]}
          />
        </Match>
      </Switch>
    );
  }

  return {
    id: 'github',
    name: 'GitHub',
    // The held connection's source, else the catalog's; the account link
    // is Macro's own where the catalog has no word on it.
    get source() {
      return capability()?.source ?? offer().source ?? 'macro';
    },
    icon: providerIcon('github'),
    get description() {
      const summary = t('settingsIntegrations.githubDescription');
      const username = link.username();
      return username ? `@${username} · ${summary}` : summary;
    },
    get status() {
      return status();
    },
    get statusLabel() {
      if (notHeld()) return offer().statusLabel;
      return capability()?.status === 'action-required'
        ? t('settingsIntegrations.statusReconnectRequired')
        : undefined;
    },
    get muted() {
      return !connectable();
    },
    notices: (
      <RowNotices
        notices={notHeld() ? offer().notices : (capability()?.notices ?? [])}
        app="GitHub"
      />
    ),
    Actions,
  };
}

/**
 * Slack export import for team admins, else the agent-led channel import
 * when it is `offered`.
 */
function SlackImportAction(props: { offered: boolean }) {
  const teams = useUserTeamsQuery();
  const team = () => (teams.isSuccess ? teams.data[0] : undefined);
  return (
    <Show
      when={team()}
      keyed
      fallback={<OfferedSlackImport offered={props.offered} />}
    >
      {(found) => <TeamSlackImport team={found} offered={props.offered} />}
    </Show>
  );
}

function OfferedSlackImport(props: { offered: boolean }) {
  return (
    <Show when={props.offered}>
      <ImportAction appSlug="slack" name="Slack" />
    </Show>
  );
}

function TeamSlackImport(props: { team: TeamSummary; offered: boolean }) {
  const { isAdminOrOwner } = useTeamViewer(() => props.team);
  return (
    <Show
      when={isAdminOrOwner()}
      fallback={<OfferedSlackImport offered={props.offered} />}
    >
      <SlackImport
        teamId={props.team.id}
        isAdmin
        trigger={(onOpen) => (
          <ConnectAction
            label="Import"
            variant="neutral"
            ariaLabel="Import from Slack"
            onClick={() => {
              const active = document.activeElement;
              if (active instanceof HTMLButtonElement) onOpen(active);
            }}
          />
        )}
      />
    </Show>
  );
}

/** Slack, Linear and Notion: agent tools with Macro's importer beside them. */
/**
 * A featured app's row name and badges. A held connection is that
 * provider's own: its name (a provider such as "Notion API" is not the
 * "Notion" Macro features) and what it offers. Otherwise Macro's featured
 * row.
 */
export function agentProviderDisplay(
  provider: Exclude<CuratedAiProvider, 'github'>,
  held: Capability | undefined
): { name: string; kind: IntegrationKind[] } {
  const featured: { name: string; kind: IntegrationKind[] } = {
    name: CURATED_AI[provider].title,
    kind: ['mcp'],
  };
  if (!held) return featured;
  return {
    name: held.account || featured.name,
    kind: surfaceKinds(held.surfaces),
  };
}

export function useAgentProviderItem(
  model: Accessor<ConnectionsModel>,
  provider: Exclude<CuratedAiProvider, 'github'>
): IntegrationItem {
  const view = useConnectionsView();
  const display = () =>
    agentProviderDisplay(provider, capabilityFor(model(), provider));
  const name = () => display().name;
  const status = () => agentToolStatus(model, provider);
  const offer = useFeaturedOffer(provider);
  // Before connecting, the catalog decides whether the app can be connected.
  const notHeld = () => status() === 'available';
  const connectable = () => !notHeld() || offer().connectable;
  // Before connecting, Import connects first; after, the connection must
  // provide what the import reads.
  const importOffered = () =>
    status() === 'available' ||
    (capabilityFor(model(), provider)?.importAvailable ?? false);

  function Actions() {
    return (
      <Show when={connectable()}>
        <Show
          when={provider === 'slack'}
          fallback={
            <Show when={importOffered()}>
              <ImportAction appSlug={provider} name={name()} />
            </Show>
          }
        >
          <SlackImportAction offered={importOffered()} />
        </Show>
        <ConnectAction
          label={status() === 'available' ? 'Connect' : 'Manage'}
          variant={status() === 'available' ? 'connect' : 'neutral'}
          ariaLabel={`${status() === 'available' ? 'Connect' : 'Manage'} ${name()}`}
          onClick={() => view.openProvider(provider)}
        />
      </Show>
    );
  }

  return {
    id: provider,
    get name() {
      return name();
    },
    get kind() {
      return display().kind;
    },
    icon: providerIcon(provider),
    description: CURATED_AI[provider].outcome,
    get status() {
      return status();
    },
    get statusLabel() {
      return notHeld() ? offer().statusLabel : undefined;
    },
    get muted() {
      return !connectable();
    },
    notices: (
      <RowNotices
        notices={
          notHeld()
            ? offer().notices
            : (capabilityFor(model(), provider)?.notices ?? [])
        }
        app={name()}
      />
    ),
    // The held connection's source; before connecting, the catalog's word
    // on who connecting it would go through.
    get source() {
      return capabilityFor(model(), provider)?.source ?? offer().source;
    },
    Actions,
  };
}

export function useGranolaItem(): IntegrationItem {
  const granola = createGranolaConnection();
  const offer = useFeaturedOffer(GRANOLA_APP_SLUG);
  const source = () => granola.source() ?? offer().source;
  // Before connecting, the catalog decides whether Granola can be connected.
  const notHeld = () => granola.status() === 'available';
  const connectable = () => !notHeld() || offer().connectable;
  async function connectAfterNotice() {
    const goOn = await confirmThirdPartyConnect(source(), { app: 'Granola' });
    if (goOn) await granola.connect();
  }

  function Actions() {
    return (
      <Switch>
        <Match when={granola.status() === 'connected'}>
          <ConnectAction
            label="Disconnect"
            variant="danger"
            onClick={() =>
              fireAndForget(granola.disconnect(), 'granola-settings')
            }
            disabled={granola.disconnecting()}
          />
        </Match>
        <Match when={granola.status() === 'disabled'}>
          <ConnectAction
            label="Resume"
            onClick={() => fireAndForget(granola.connect(), 'granola-settings')}
            loading={granola.connecting()}
          />
        </Match>
        <Match
          when={
            (granola.status() === 'available' && connectable()) ||
            granola.status() === 'needs-reauth'
          }
        >
          <ConnectAction
            label="Connect"
            ariaLabel="Connect Granola"
            onClick={() =>
              fireAndForget(
                granola.status() === 'available'
                  ? connectAfterNotice()
                  : granola.connect(),
                'granola-settings'
              )
            }
            loading={granola.connecting()}
          />
        </Match>
      </Switch>
    );
  }

  return {
    id: 'granola',
    name: 'Granola',
    icon: (
      <ConnectorIcon
        appSlug={GRANOLA_APP_SLUG}
        iconUrl={GRANOLA_ICON_URL}
        class="size-5"
      />
    ),
    get description() {
      return t('settingsIntegrations.granolaDescription');
    },
    get source() {
      return source();
    },
    get status(): IntegrationStatus {
      const status = granola.status();
      if (status === 'connected') return 'connected';
      if (status === 'disabled') return 'disconnected';
      if (status === 'needs-reauth') return 'attention';
      return 'available';
    },
    get muted() {
      return !connectable();
    },
    notices: (
      <RowNotices notices={notHeld() ? offer().notices : []} app="Granola" />
    ),
    get statusLabel() {
      return match(granola.status())
        .with('available', () => offer().statusLabel)
        .with('disabled', () => t('settingsIntegrations.statusPaused'))
        .with('needs-reauth', () =>
          t('settingsIntegrations.statusReconnectRequired')
        )
        .with('connected', () =>
          granola.syncs()
            ? undefined
            : t('settingsIntegrations.statusMeetingsDontSync')
        )
        .otherwise(() => undefined);
    },
    Actions,
  };
}

/** Macro MCP setup for AI apps, and local coding agents when available. */
export function aiAppItems(hosts: IntegrationItemHosts): IntegrationItem[] {
  const items: IntegrationItem[] = [
    {
      id: 'macro-mcp',
      get name() {
        return t('settingsIntegrations.macroMcpName');
      },
      kind: 'mcp',
      // Macro's own MCP server.
      source: 'macro',
      icon: <ClaudeIcon />,
      get description() {
        return t('settingsIntegrations.macroMcpDescription');
      },
      status: 'available',
      Actions: () => (
        <ConnectAction
          label={t('settingsIntegrations.setUp')}
          variant="neutral"
          ariaLabel={t('settingsIntegrations.macroMcpSetUpNamed')}
          onClick={hosts.onOpenMacroMcp}
        />
      ),
    },
  ];
  const openLocal = hosts.onOpenLocalAgents;
  if (openLocal) {
    items.push({
      id: 'local-agents',
      get name() {
        return t('settingsIntegrations.localAgentsName');
      },
      // Paired with Macro itself.
      source: 'macro',
      icon: <DesktopIcon />,
      get description() {
        return t('settingsIntegrations.localAgentsDescription');
      },
      status: 'available',
      Actions: () => (
        <ConnectAction
          label={t('settingsIntegrations.setUp')}
          variant="neutral"
          ariaLabel={t('settingsIntegrations.localAgentsSetUpNamed')}
          onClick={openLocal}
        />
      ),
    });
  }
  return items;
}
