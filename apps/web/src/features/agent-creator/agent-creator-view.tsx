import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { agentInitial } from '@core/user/agent-initial';
import { fireAndForget } from '@core/util/fireAndForget';
import { openTeamAgentDirectMessage } from '@core/util/open-team-agent-direct-message';
import { getWebOrigin } from '@core/util/webOrigin';
import { useComputerOfferQuery } from '@queries/computers/computers';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery, useIsTeamAdmin } from '@queries/team/teams';
import { useCreateTeamAgentMutation } from '@queries/team-agents/team-agents';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button } from '@ui';
import { type JSX, Match, onCleanup, Show, Switch } from 'solid-js';
import { useInviteAgentsAccess } from '../settings/primitives/can-invite-agents';
import type { ConfirmComputer } from './components/confirm-step';
import { agentFacePath } from './core/character';
import { createAgentCreator } from './primitives/create-agent-creator';
import { AgentCreator } from './views/agent-creator';
import { MobileAgentCreator } from './views/mobile/agent-creator';
import type { AgentCreatorModel } from './views/shared/creator-form';

/**
 * The agent creator for the viewer's team, wired to the app: the computer
 * offer, the invite, and the agent's DM it hands over to. Owners
 * and admins only, with agent teammates and computers rolled out.
 */
export function AgentCreatorView() {
  const team = useCurrentTeamQuery();
  const isAdmin = useIsTeamAdmin();
  const access = useInviteAgentsAccess(() => isAdmin());
  const teamId = () =>
    queryReadyGate(team) ? (team.data?.team.id ?? undefined) : undefined;

  return (
    <div class="h-full min-h-0 bg-panel" data-agent-creator>
      <Switch>
        <Match when={access() === 'allowed' && teamId()} keyed>
          {(id) => <ProductionAgentCreator teamId={id} />}
        </Match>
        <Match when={team.isError && !team.data}>
          <CreatorMessage>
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
          </CreatorMessage>
        </Match>
        <Match when={queryReadyGate(team) && access() === 'not_admin'}>
          <CreatorMessage>{t('agentCreator.notAllowed')}</CreatorMessage>
        </Match>
        <Match when={access() === 'not_enabled'}>
          <CreatorMessage>{t('teamAgents.notEnabled')}</CreatorMessage>
        </Match>
      </Switch>
    </div>
  );
}

/** A line in place of the creator, clear of touch's floating chrome. */
function CreatorMessage(props: { children: JSX.Element }) {
  return (
    <div class="mx-auto flex max-w-md flex-wrap items-center gap-2 px-5 py-10 text-sm text-ink-muted touch:pt-[calc(var(--mobile-content-inset-top,0px)+2.5rem)]">
      {props.children}
    </div>
  );
}

function ProductionAgentCreator(props: { teamId: string }) {
  const layout = useSplitLayout();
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
  });
  const openAgent = async (agent: TeamAgent) => {
    let placed = false;
    const opened = await openTeamAgentDirectMessage(agent.userId, (content) => {
      if (disposed) return;
      placed = layout.replaceSplit({ content }) !== undefined;
    });
    return opened && placed;
  };

  const creator = createAgentCreator({
    teamId: props.teamId,
    computerOnSale: () => onSale() !== undefined,
    computerKnown: () => loaded() !== undefined,
    // The server keeps a picture's address; the preset faces are the app's.
    faceUrl: (preset) => `${getWebOrigin()}${agentFacePath(preset)}`,
    create: (request, span) =>
      create.mutateAsync({
        teamId: props.teamId,
        request,
        parentSpan: span,
      }),
    openAgent,
  });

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

  return (
    <Show when={isTouchDevice()} fallback={<AgentCreator model={model} />}>
      <MobileAgentCreator model={model} />
    </Show>
  );
}
