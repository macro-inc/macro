import { SlackImport } from '@app/features/slack-import/slack-import';
import { toast } from '@core/component/Toast/Toast';
import { ConnectedAppIcon } from '@core/connectors/ConnectedAppIcon';
import { createConnectAction } from '@core/connectors/connect-action';
import { announceTo } from '@core/connectors/removal';
import { ENABLE_EMAIL } from '@core/constant/featureFlags';
import { useEmailLinks } from '@core/email-link';
import { BetaBadge } from '@core/email-link/BetaBadge';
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
import { GRANOLA_APP_SLUG } from '../../granola-connect/core/granola';
import { createGranolaConnection } from '../../granola-connect/primitives/create-granola-connection';
import { useConnectInbox } from '../Email';
import { GITHUB_APP_INSTALL_URL, useGithubAccountLink } from '../GitHub';
import { ConnectAction } from '../integration-ui';
import { useTeamViewer } from '../Team';
import { ConnectionRowActions } from './connection-more';
import { ImportAction } from './import-action';
import type { IntegrationItem, IntegrationStatus } from './integrations-list';
import {
  type CapabilityStatus,
  type ConnectionsModel,
  CURATED_AI,
  type CuratedAiProvider,
  capabilityFor,
  connectedAccountStatus,
} from './model';
import { providerIcon } from './provider-meta';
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

const CONNECT_LABELS: Record<EmailLink['provider'], string> = {
  GMAIL: 'Connect a Google Workspace account',
  OUTLOOK: 'Connect an Outlook account',
  IMAP: 'Connect an IMAP inbox',
};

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
      description:
        'Sync Gmail or Google Workspace inboxes into Email and Calendar.',
    },
    OUTLOOK: {
      id: 'outlook',
      name: 'Outlook',
      icon: <OutlookIcon />,
      description:
        'Sync Outlook.com or Microsoft 365 inboxes into Email and Calendar.',
    },
    IMAP: {
      id: 'imap',
      name: 'IMAP / SMTP',
      icon: <EnvelopeIcon />,
      description: 'Read and send email through your existing mail server.',
    },
  }[provider];
  return {
    id: details.id,
    name: details.name,
    badge: provider === 'GMAIL' ? undefined : <BetaBadge />,
    kind: 'native',
    icon: details.icon,
    get description() {
      if (links().length > 0)
        return links()
          .map((link) => link.email_address)
          .join(', ');
      return details.description;
    },
    categories: provider === 'IMAP' ? ['Email'] : ['Email', 'Calendar'],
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
      return links().length > 1 ? `${links().length} accounts` : undefined;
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
          label={linksFor(provider).length > 0 ? 'Add account' : 'Connect'}
          ariaLabel={CONNECT_LABELS[provider]}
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
 * connected is the connectors list's answer: when GitHub connects through the
 * connector service, a linked account does not count. The link supplies only the username and
 * the GitHub App setup.
 */
export function useGithubItem(
  model: Accessor<ConnectionsModel>
): IntegrationItem {
  const link = useGithubAccountLink();
  const view = useConnectionsView();
  const remove = useRemoveConnectorMutation();
  const capability = () => capabilityFor(model(), 'github');
  const status = () => agentToolStatus(model, 'github');
  const { connect, busy } = createConnectAction({
    key: () => GITHUB_CONNECTOR_KEY,
    name: () => 'GitHub',
  });
  const startConnect = () => fireAndForget(connect(), 'github-settings');
  const disconnect = () =>
    remove.mutate(
      { key: GITHUB_CONNECTOR_KEY, announce: announceTo('GitHub') },
      { onError: () => toast.failure('Failed to disconnect GitHub') }
    );

  function Actions() {
    return (
      <Switch
        fallback={
          <ConnectAction
            label="Connect"
            ariaLabel="Connect GitHub"
            onClick={startConnect}
            loading={busy()}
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
                label: 'Agent tools',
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
    kind: 'native',
    icon: providerIcon('github'),
    get description() {
      const summary =
        'Pull request reviews and status in Macro, and repository access for agents.';
      const username = link.username();
      return username ? `@${username} · ${summary}` : summary;
    },
    categories: ['Code', 'Agent tools'],
    get status() {
      return status();
    },
    get statusLabel() {
      const held = capability();
      if (held?.status === 'action-required') return 'Reconnect required';
      return held && connectedAccountStatus(held.status, held.accountLabel);
    },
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

const AGENT_PROVIDER_CATEGORIES: Record<CuratedAiProvider, string[]> = {
  github: ['Code', 'Agent tools'],
  linear: ['Tasks', 'Agent tools'],
  notion: ['Docs', 'Agent tools'],
  slack: ['Chat', 'Agent tools'],
};

/** Slack, Linear and Notion: agent tools with Macro's importer beside them. */
export function useAgentProviderItem(
  model: Accessor<ConnectionsModel>,
  provider: Exclude<CuratedAiProvider, 'github'>
): IntegrationItem {
  const view = useConnectionsView();
  const name = CURATED_AI[provider].title;
  const status = () => agentToolStatus(model, provider);
  // Before connecting, Import connects first; after, the connection must
  // provide what the import reads, or connecting for the import must add it.
  const importOffered = () => {
    const capability = capabilityFor(model(), provider);
    return (
      status() === 'available' ||
      (capability?.importAvailable ?? false) ||
      (capability?.importConnectable ?? false)
    );
  };

  function Actions() {
    return (
      <>
        <Show
          when={provider === 'slack'}
          fallback={
            <Show when={importOffered()}>
              <ImportAction appSlug={provider} name={name} />
            </Show>
          }
        >
          <SlackImportAction offered={importOffered()} />
        </Show>
        <ConnectAction
          label={status() === 'available' ? 'Connect' : 'Manage'}
          variant={status() === 'available' ? 'connect' : 'neutral'}
          ariaLabel={`${status() === 'available' ? 'Connect' : 'Manage'} ${name}`}
          onClick={() => view.openProvider(provider)}
        />
      </>
    );
  }

  return {
    id: provider,
    name,
    kind: 'mcp',
    icon: providerIcon(provider),
    description: CURATED_AI[provider].outcome,
    categories: AGENT_PROVIDER_CATEGORIES[provider],
    get status() {
      return status();
    },
    get statusLabel() {
      const held = capabilityFor(model(), provider);
      return held && connectedAccountStatus(held.status, held.accountLabel);
    },
    Actions,
  };
}

export function useGranolaItem(): IntegrationItem {
  const granola = createGranolaConnection();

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
            granola.status() === 'available' ||
            granola.status() === 'needs-reauth'
          }
        >
          <ConnectAction
            label="Connect"
            ariaLabel="Connect Granola"
            onClick={() => fireAndForget(granola.connect(), 'granola-settings')}
            loading={granola.connecting()}
          />
        </Match>
      </Switch>
    );
  }

  return {
    id: 'granola',
    name: 'Granola',
    kind: 'native',
    icon: <ConnectedAppIcon appSlug={GRANOLA_APP_SLUG} class="size-5" />,
    description:
      'Import Granola meetings into Calls to make transcripts available to agents and team-level memory.',
    categories: ['Meetings'],
    get status(): IntegrationStatus {
      const status = granola.status();
      if (status === 'connected') return 'connected';
      if (status === 'disabled') return 'disconnected';
      if (status === 'needs-reauth') return 'attention';
      return 'available';
    },
    get statusLabel() {
      return match(granola.status())
        .with('disabled', () => 'Paused')
        .with('needs-reauth', () => 'Reconnect required')
        .with('connected', () =>
          granola.syncs() ? undefined : "Connected · Meetings don't sync"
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
      name: 'Claude Code, Codex, and ChatGPT',
      kind: 'mcp',
      icon: <ClaudeIcon />,
      description:
        'Use your Macro workspace from Claude Code, Codex, ChatGPT, Claude.ai, and IDEs through the Macro MCP server.',
      categories: ['AI apps'],
      status: 'available',
      Actions: () => (
        <ConnectAction
          label="Set up"
          variant="neutral"
          ariaLabel="Set up Macro in AI apps"
          onClick={hosts.onOpenMacroMcp}
        />
      ),
    },
  ];
  const openLocal = hosts.onOpenLocalAgents;
  if (openLocal) {
    items.push({
      id: 'local-agents',
      name: 'Coding agents on your computer',
      kind: 'native',
      icon: <DesktopIcon />,
      description:
        'Pair your computer so Macro agents run on Claude Code, Codex, OpenCode, OpenClaw, or Hermes there, with each session streamed into Macro.',
      categories: ['AI apps'],
      status: 'available',
      Actions: () => (
        <ConnectAction
          label="Set up"
          variant="neutral"
          ariaLabel="Set up local agents"
          onClick={openLocal}
        />
      ),
    });
  }
  return items;
}
