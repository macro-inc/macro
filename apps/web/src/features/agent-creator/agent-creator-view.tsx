import {
  agentDmRouteId,
  isAgentsWorkspaceRoute,
} from '@app/features/agents-view/core/route';
import { leaveAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { agentInitial } from '@core/user/agent-initial';
import { fireAndForget } from '@core/util/fireAndForget';
import { openTeamAgentDirectMessage } from '@core/util/open-team-agent-direct-message';
import XIcon from '@icon/system/regular/x.svg';
import { useComputerOfferQuery } from '@queries/computers/computers';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery, useIsTeamAdmin } from '@queries/team/teams';
import { useCreateTeamAgentMutation } from '@queries/team-agents/team-agents';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button } from '@ui';
import {
  createEffect,
  type JSX,
  Match,
  onCleanup,
  onMount,
  Switch,
} from 'solid-js';
import { useInviteAgentsAccess } from '../settings/primitives/can-invite-agents';
import {
  TeammateSidebarProvider,
  TeammateSidebarToggle,
} from '../teammate-sidebar/views/teammate-sidebar';
import { AgentFaceAvatar } from './components/agent-face-avatar';
import type { ConfirmComputer } from './components/confirm-step';
import { leaveAgentCreator } from './leave-agent-creator';
import {
  agentDraft,
  dismissAgentDraft,
  settleAgentDraft,
  updateAgentDraft,
} from './primitives/agent-drafts';
import { createAgentCreator } from './primitives/create-agent-creator';
import { storeFace } from './queries/store-face';
import { AgentCreatorConversation } from './views/agent-creator-conversation';
import type { AgentCreatorModel } from './views/shared/creator-form';

/**
 * Where the creator's conversation is shown: its header parts and body. The
 * host puts `TeammateSidebarFrame` around its header and body, as a DM does,
 * so the sidebar runs the full height beside a header the host draws.
 */
export type AgentCreatorHost = (parts: {
  /** The agent's face and name, as a DM's header shows the other person. */
  title: JSX.Element;
  /** The header's actions: the teammate sidebar's toggle. */
  actions: JSX.Element;
  body: JSX.Element;
}) => JSX.Element;

/**
 * The agent creator for the viewer's team, as a conversation with the agent
 * being invited: the DM's header, the teammate sidebar beside it, and the
 * steps where the conversation will be. Owners and admins only, with agent
 * teammates and computers rolled out.
 */
export function AgentCreatorView(props: {
  draftId: string;
  host: AgentCreatorHost;
}) {
  const panel = useSplitPanelOrThrow();
  const team = useCurrentTeamQuery();
  const isAdmin = useIsTeamAdmin();
  const access = useInviteAgentsAccess(() => isAdmin());
  const teamId = () =>
    queryReadyGate(team) ? (team.data?.team.id ?? undefined) : undefined;
  const dismiss = () =>
    leaveAgentCreator({
      draftId: props.draftId,
      content: panel.handle.content(),
      handle: panel.handle,
      dismissDraft: dismissAgentDraft,
      leaveAgents: leaveAgentsPage,
    });
  const message = (children: JSX.Element) =>
    props.host({
      title: (
        <span class="truncate text-sm font-semibold">
          {t('agentCreator.title')}
        </span>
      ),
      actions: (
        <HeaderActionButton
          size="icon-md"
          label={t('agentCreator.close')}
          tooltip={t('agentCreator.close')}
          onClick={dismiss}
          icon={
            <XIcon
              aria-hidden="true"
              class="pointer-events-none size-4 shrink-0 touch:size-6"
            />
          }
        />
      ),
      body: (
        <CreatorMessage onDismiss={dismiss} isActive={panel.isPanelActive}>
          {children}
        </CreatorMessage>
      ),
    });

  return (
    <>
      {/* A page of its own on phones: the floating New button stands down
          while it shows. */}
      <FloatRegion region="accessory" />
      <Switch>
        <Match when={access() === 'allowed' && teamId()} keyed>
          {(id) => (
            <ProductionAgentCreator
              teamId={id}
              draftId={props.draftId}
              host={props.host}
              onDismiss={dismiss}
            />
          )}
        </Match>
        <Match when={team.isError && !team.data}>
          {message(
            <>
              <span>{t('agentCreator.teamFailed')}</span>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={() =>
                  fireAndForget(team.refetch(), 'agent-creator.team')
                }
              >
                {t('agentCreator.tryAgain')}
              </Button>
            </>
          )}
        </Match>
        <Match when={queryReadyGate(team) && access() === 'not_admin'}>
          {message(t('agentCreator.notAllowed'))}
        </Match>
        <Match when={access() === 'not_enabled'}>
          {message(t('teamAgents.notEnabled'))}
        </Match>
      </Switch>
    </>
  );
}

/** A line in place of the creator, clear of touch's floating chrome. */
function CreatorMessage(props: {
  children: JSX.Element;
  onDismiss: () => void;
  isActive: () => boolean;
}) {
  onMount(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (
        event.key !== 'Escape' ||
        event.defaultPrevented ||
        event.isComposing ||
        event.metaKey ||
        event.ctrlKey ||
        event.altKey ||
        !props.isActive()
      ) {
        return;
      }
      event.preventDefault();
      props.onDismiss();
    };
    document.addEventListener('keydown', onKeyDown);
    onCleanup(() => document.removeEventListener('keydown', onKeyDown));
  });

  return (
    <div class="mx-auto flex max-w-md flex-wrap items-center gap-2 px-5 py-10 text-sm text-ink-muted touch:pt-[calc(var(--mobile-content-inset-top,0px)+2.5rem)]">
      {props.children}
    </div>
  );
}

/** The component route a split shows, as the Agents workspace names it. */
function componentRoute(content: SplitContent): string | undefined {
  if (content.type !== 'component') return;
  const route = content.params?.agentsRoute;
  return typeof route === 'string' ? route : content.id;
}

function ProductionAgentCreator(props: {
  teamId: string;
  draftId: string;
  host: AgentCreatorHost;
  onDismiss: () => void;
}) {
  const layout = useSplitLayout();
  const panel = useSplitPanelOrThrow();
  const draftId = props.draftId;
  // Opened beside the Agents sidebar, the new DM stays there; elsewhere it
  // opens as the channel.
  const dmContent = (content: SplitContent): SplitContent => {
    const hostRoute = componentRoute(panel.handle.content());
    if (
      content.type === 'channel' &&
      hostRoute &&
      isAgentsWorkspaceRoute(hostRoute)
    )
      return { type: 'component', id: agentDmRouteId(content.id) };
    return content;
  };
  const offer = useComputerOfferQuery(() => true);
  const create = useCreateTeamAgentMutation();
  // A cached offer stays through a failed refetch (FE-48).
  const loaded = () => (offer.isPending ? undefined : offer.data);
  const onSale = () => {
    const current = loaded();
    return current && !current.soldOut ? current : undefined;
  };
  // The DM replaces the creator only while it is still on screen.
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    // Left without Add: the draft ends with its creator.
    dismissAgentDraft(draftId);
  });
  const openAgent = async (agent: TeamAgent) => {
    let placed = false;
    const opened = await openTeamAgentDirectMessage(agent.userId, (content) => {
      if (disposed) return;
      // The DM takes the draft's place, in the list and in Back.
      placed =
        layout.replaceSplit({
          content: dmContent(content),
          mergeHistory: true,
        }) !== undefined;
      if (placed && content.type === 'channel')
        settleAgentDraft(props.draftId, content.id);
    });
    return opened && placed;
  };

  const creator = createAgentCreator({
    teamId: props.teamId,
    initial: agentDraft(props.draftId),
    computerOnSale: () => onSale() !== undefined,
    computerKnown: () => loaded() !== undefined,
    storeFace,
    create: (request, span) =>
      create.mutateAsync({
        teamId: props.teamId,
        request,
        parentSpan: span,
      }),
    openAgent,
  });
  // The Agents list's row shows what was filled so far.
  createEffect(() =>
    updateAgentDraft(props.draftId, {
      name: creator.state.name,
      face: creator.state.face,
      role: creator.state.role,
      personality: creator.state.personality,
    })
  );

  const model: AgentCreatorModel = {
    creator,
    computer: (): ConfirmComputer => {
      if (offer.isPending) return { kind: 'loading' };
      if (!loaded())
        return {
          kind: 'failed',
          retry: () => fireAndForget(offer.refetch(), 'agent-creator.offer'),
        };
      const current = onSale();
      return current ? { kind: 'ready', offer: current } : { kind: 'none' };
    },
    initialOf: agentInitial,
  };
  const name = () => creator.state.name.trim() || t('agentCreator.newAgent');
  const initial = () => agentInitial(name());
  const face = () => (
    <AgentFaceAvatar face={creator.state.face} initial={initial()} />
  );

  return (
    <TeammateSidebarProvider
      channelId={props.draftId}
      teammate={undefined}
      draft={{
        get name() {
          return name();
        },
        get role() {
          return creator.state.role.trim();
        },
        get face() {
          return face();
        },
      }}
    >
      {props.host({
        title: (
          <div class="ph-no-capture flex min-w-0 shrink items-center gap-2">
            <span class="inline-flex size-5 shrink-0">{face()}</span>
            <span class="truncate text-sm font-semibold" data-agent-draft-name>
              {name()}
            </span>
          </div>
        ),
        actions: <TeammateSidebarToggle />,
        body: (
          <AgentCreatorConversation
            model={model}
            name={name()}
            face={face()}
            onDismiss={props.onDismiss}
            isActive={panel.isPanelActive}
          />
        ),
      })}
    </TeammateSidebarProvider>
  );
}
