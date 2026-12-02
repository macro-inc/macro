import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { agentInitial } from '@core/user/agent-initial';
import { fireAndForget } from '@core/util/fireAndForget';
import { openTeamAgentDirectMessage } from '@core/util/open-team-agent-direct-message';
import { useComputerPurchaseOffersQuery } from '@queries/computers/computers';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery, useIsTeamAdmin } from '@queries/team/teams';
import { useCreateTeamAgentMutation } from '@queries/team-agents/team-agents';
import { Match, Show, Switch } from 'solid-js';
import { openBilling } from '../notifications/computer-setup-toast';
import { useInviteAgentsAccess } from '../settings/primitives/can-invite-agents';
import type { ConfirmComputer } from './components/confirm-step';
import { agentComputerOffer } from './core/pricing';
import { createAgentCreator } from './primitives/create-agent-creator';
import { createAgentCreatorDraft } from './primitives/creator-draft';
import { AgentCreator } from './views/agent-creator';
import { MobileAgentCreator } from './views/mobile/agent-creator';
import type { AgentCreatorModel } from './views/shared/creator-form';

/**
 * The agent creator for the viewer's team, wired to the app: the computer
 * offer and card, the invite, and the agent's DM it hands over to. Owners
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
        <Match when={queryReadyGate(team) && access() === 'not_admin'}>
          <p class="mx-auto max-w-md px-5 py-10 text-sm text-ink-muted">
            {t('agentCreator.notAllowed')}
          </p>
        </Match>
        <Match when={access() === 'not_enabled'}>
          <p class="mx-auto max-w-md px-5 py-10 text-sm text-ink-muted">
            {t('teamAgents.notEnabled')}
          </p>
        </Match>
      </Switch>
    </div>
  );
}

function ProductionAgentCreator(props: { teamId: string }) {
  const layout = useSplitLayout();
  const offers = useComputerPurchaseOffersQuery(() => true);
  const create = useCreateTeamAgentMutation();
  const draft = createAgentCreatorDraft(props.teamId);
  const offer = () =>
    offers.isSuccess ? agentComputerOffer(offers.data.sizes) : undefined;

  const creator = createAgentCreator({
    teamId: props.teamId,
    computer: () => offer()?.size,
    computerKnown: () => offers.isSuccess,
    create: (request, span) =>
      create.mutateAsync({
        teamId: props.teamId,
        request,
        parentSpan: span,
      }),
    openAgent: (agent) =>
      openTeamAgentDirectMessage(agent.userId, (content) =>
        layout.replaceSplit({ content })
      ),
    openBilling,
    initial: draft.initial,
    saveDraft: draft.save,
    forgetDraft: draft.forget,
  });

  const model: AgentCreatorModel = {
    creator,
    computer: (): ConfirmComputer => {
      if (offers.isPending) return { kind: 'loading' };
      if (!offers.isSuccess)
        return {
          kind: 'failed',
          retry: () => fireAndForget(offers.refetch(), 'agent-creator.offers'),
        };
      const current = offer();
      return current ? { kind: 'ready', offer: current } : { kind: 'none' };
    },
    card: () => {
      if (!offers.isSuccess) return undefined;
      return offers.data.card ?? null;
    },
    initialOf: agentInitial,
  };

  return (
    <Show when={isTouchDevice()} fallback={<AgentCreator model={model} />}>
      <MobileAgentCreator model={model} />
    </Show>
  );
}
