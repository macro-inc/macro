import {
  type PriorityCollapser,
  useRegisterPriorityCollapseItem,
} from '@app/components/priority-collapse/createPriorityCollapser';
import { t } from '@app/lib/i18n';
import { useChannelParticipants } from '@channel/use-channel-participants';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { isAgentAccount, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import { useComputersQuery } from '@queries/computers/computers';
import { useIsTeamAdmin } from '@queries/team/teams';
import { useRemoveTeamAgentMutation } from '@queries/team-agents/team-agents';
import type { ComputerStatus } from '@service-auth/computers';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button, ConfirmDialog, cn, Spinner } from '@ui';
import { EmptyStatePanel } from '@ui/components/EmptyStatePanel';
import { createSignal, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { openBilling } from '../../notifications/computer-setup-toast';
import { SetupProgressList } from '../computers/components/setup-progress-header';
import { useSetupElapsed } from '../computers/primitives/setup-elapsed';
import {
  type AgentSetupStage,
  agentSetupStages,
  type TeamAgentRunState,
  teamAgentComputer,
} from '../core/team-agent-setup';
import {
  type BuyAgainProblem,
  useBuyTeamAgentComputerAgain,
  useRetryTeamAgentSetup,
  useTeamAgentStatus,
} from '../primitives/team-agent-status';

/** The agent account on the other side of a DM, if it is one. */
function useDmAgentAccount(channelId: () => string) {
  const userId = useUserId();
  const participants = useChannelParticipants(channelId);
  return () => {
    const ids = participants.ids();
    const other = ids.find((id) => id !== userId());
    // A DM has two people; only an agent account can be a team agent.
    if (!other || ids.length !== 2) return undefined;
    return isAgentAccount(tryMacroId(other)) ? other : undefined;
  };
}

export type NotRunning = Exclude<TeamAgentRunState, 'running'>;

function notRunning(
  state: TeamAgentRunState | undefined
): NotRunning | undefined {
  return state === 'running' ? undefined : state;
}

function bannerText(state: NotRunning, name: string): string {
  return match(state)
    .with('setting_up', () => t('teamAgents.dmSettingUp', { name }))
    .with('setup_failed', () => t('teamAgents.dmSetupFailed', { name }))
    .with('payment_declined', () => t('teamAgents.paymentDeclined', { name }))
    .with('offline', () => t('teamAgents.dmOffline', { name }))
    .with('not_running', () => t('teamAgents.dmNotRunning', { name }))
    .exhaustive();
}

function chipText(state: NotRunning): string {
  return match(state)
    .with('setting_up', () => t('teamAgents.statusProvisioning'))
    .with('setup_failed', () => t('teamAgents.statusSetupFailed'))
    .with('payment_declined', () => t('teamAgents.statusPaymentDeclined'))
    .with('offline', () => t('teamAgents.statusOffline'))
    .with('not_running', () => t('teamAgents.statusNotRunning'))
    .exhaustive();
}

function buyAgainProblemText(problem: BuyAgainProblem, name: string) {
  return match(problem)
    .with('no_room', () => t('teamAgents.buyAgainNoRoom', { name }))
    .with('confirming', () => t('teamAgents.buyAgainConfirming', { name }))
    .with('has_computer', () => t('teamAgents.buyAgainHasComputer', { name }))
    .with('failed', () => t('teamAgents.buyAgainFailed', { name }))
    .exhaustive();
}

/**
 * Above the composer in a DM with an agent teammate that isn't running:
 * what to expect from a message sent now. Messages still send; owners and
 * admins can retry a failed setup from here, or, after a declined card,
 * update the card and buy the agent a computer again.
 */
export function TeamAgentDmBanner(props: {
  channelId: string;
  /** The DM is empty, so its setup panel says what the banner would. */
  setupShown: boolean;
}) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return (
    <TeamAgentStatusBanner
      userId={agentUserId()}
      setupShown={props.setupShown}
    />
  );
}

/** The banner for the agent teammate `userId` names; nothing for anyone else. */
export function TeamAgentStatusBanner(props: {
  userId: string | undefined;
  setupShown?: boolean;
}) {
  const status = useTeamAgentStatus(() => props.userId);
  const isAdmin = useIsTeamAdmin();
  const retry = useRetryTeamAgentSetup();
  const buyAgain = useBuyTeamAgentComputerAgain();
  const state = () => {
    const current = notRunning(status.state());
    if (props.setupShown && setupPanelState(current)) return undefined;
    return current;
  };

  return (
    <Show when={status.agent() && state()}>
      {(current) => (
        <div class="mb-2 flex w-full justify-center touch:px-(--mobile-chrome-gutter) touch:pointer-events-auto">
          <div
            role="status"
            data-agent-dm-status={current()}
            class="macro-message-width flex w-full min-w-0 flex-wrap items-center gap-2.5 rounded-2xl border border-edge-muted bg-panel px-3 py-2.5 text-sm text-ink"
          >
            <Show
              when={current() === 'setting_up'}
              fallback={
                <WarningCircleIcon
                  aria-hidden="true"
                  class="size-4 shrink-0 text-ink-muted"
                />
              }
            >
              <Spinner size="sm" decorative class="shrink-0" />
            </Show>
            {/* Narrow screens put the buttons under the words. */}
            <span class="min-w-[min(100%,16rem)] flex-1">
              {bannerText(current(), status.agent()?.name ?? '')}
              <Show
                when={current() === 'payment_declined' && buyAgain.problem()}
              >
                {(problem) => (
                  <span class="block text-ink-muted">
                    {buyAgainProblemText(problem(), status.agent()?.name ?? '')}
                  </span>
                )}
              </Show>
            </span>
            <Show when={current() === 'payment_declined' && isAdmin()}>
              <Button
                size="sm"
                variant="secondary"
                class="shrink-0"
                onClick={openBilling}
              >
                {t('teamAgents.updateCard')}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                class="shrink-0"
                disabled={buyAgain.pending()}
                onClick={() => {
                  const agent = status.agent();
                  if (agent)
                    fireAndForget(
                      buyAgain.run(agent),
                      'team-agent.buy_computer'
                    );
                }}
              >
                {t('teamAgents.tryAgain')}
              </Button>
            </Show>
            <Show when={current() === 'setup_failed' && isAdmin()}>
              <Button
                size="sm"
                variant="secondary"
                class="shrink-0"
                disabled={retry.pending()}
                onClick={() => {
                  const agent = status.agent();
                  if (agent)
                    fireAndForget(retry.run(agent), 'team-agent.retry');
                }}
              >
                {t('teamAgents.retrySetup')}
              </Button>
            </Show>
          </div>
        </div>
      )}
    </Show>
  );
}

/**
 * The chip in the DM's header. Given the header's `collapser`, it gives up
 * its label for a dot before the agent's name would be truncated.
 */
export function TeamAgentDmStatusChip(props: {
  channelId: string;
  collapser?: PriorityCollapser;
}) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return (
    <TeamAgentStatusChip userId={agentUserId()} collapser={props.collapser} />
  );
}

/** The chip for the agent teammate `userId` names; nothing for anyone else. */
export function TeamAgentStatusChip(props: {
  userId: string | undefined;
  collapser?: PriorityCollapser;
}) {
  const status = useTeamAgentStatus(() => props.userId);
  const state = () => notRunning(status.state());

  return (
    <Show when={status.agent() && state()}>
      {(current) => (
        <TeamAgentRunStateChip state={current()} collapser={props.collapser} />
      )}
    </Show>
  );
}

/** The chip itself, for a state that is not `running`. */
export function TeamAgentRunStateChip(props: {
  state: NotRunning;
  collapser: PriorityCollapser | undefined;
}) {
  // Registered only while the chip shows, so an empty slot never collapses.
  const compact = props.collapser
    ? useRegisterPriorityCollapseItem(props.collapser, {
        id: 'team-agent-status',
        priority: 2,
      })
    : () => false;

  return (
    <span
      data-agent-dm-chip={props.state}
      data-compact={compact() ? '' : undefined}
      title={compact() ? chipText(props.state) : undefined}
      class={cn(
        'inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border border-edge-muted py-0.5 text-xs text-ink-muted',
        compact() ? 'h-5 px-1.5' : 'px-2'
      )}
    >
      <Show
        when={props.state === 'setting_up'}
        fallback={
          <span
            aria-hidden="true"
            class="size-1.5 shrink-0 rounded-full bg-ink-extra-muted"
          />
        }
      >
        <Spinner size="sm" decorative />
      </Show>
      <span classList={{ 'sr-only': compact() }}>{chipText(props.state)}</span>
    </span>
  );
}

/** The states an empty DM's setup panel shows in place of the banner. */
type SetupPanelState = Extract<
  NotRunning,
  'setting_up' | 'setup_failed' | 'payment_declined'
>;

function setupPanelState(
  state: NotRunning | undefined
): SetupPanelState | undefined {
  if (!state) return undefined;
  return match(state)
    .returnType<SetupPanelState | undefined>()
    .with('setting_up', 'setup_failed', 'payment_declined', (shown) => shown)
    .with('offline', 'not_running', () => undefined)
    .exhaustive();
}

/**
 * The middle of an empty DM with an agent teammate that is being added:
 * its setup steps until it says hello, or what stopped it (a failed setup,
 * with Retry and Remove agent; a declined card, with Update card and Try
 * again) for owners and admins. Nothing once it is running.
 */
export function TeamAgentDmSetup(props: {
  channelId: string;
  /** What a DM with anyone else shows. */
  fallback: JSX.Element;
}) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return (
    <Show when={agentUserId()} fallback={props.fallback}>
      {(userId) => <TeamAgentSetupPanel userId={userId()} />}
    </Show>
  );
}

/** The setup panel for the agent teammate `userId` names. */
export function TeamAgentSetupPanel(props: { userId: string | undefined }) {
  const status = useTeamAgentStatus(() => props.userId);
  const shown = () => {
    const agent = status.agent();
    const state = setupPanelState(notRunning(status.state()));
    return agent && state ? { agent, state } : undefined;
  };
  return (
    <Show when={shown()}>
      {(panel) => (
        <SetupPanelBody agent={panel().agent} state={panel().state} />
      )}
    </Show>
  );
}

function SetupPanelBody(props: { agent: TeamAgent; state: SetupPanelState }) {
  const isAdmin = useIsTeamAdmin();
  const retry = useRetryTeamAgentSetup();
  const buyAgain = useBuyTeamAgentComputerAgain();
  const remove = useRemoveTeamAgentMutation();
  const [confirmRemove, setConfirmRemove] = createSignal(false);
  // Any member can read the team's computers; the step needs the agent's.
  const computers = useComputersQuery(() => !!props.agent.computerId);
  const computer = () =>
    teamAgentComputer(
      props.agent,
      computers.isSuccess ? computers.data : undefined
    );
  const stages = () => agentSetupStages(props.agent, computer());
  const name = () => props.agent.name;

  const title = () =>
    match(props.state)
      .with('setup_failed', () =>
        t('teamAgents.dmFailedTitle', { name: name() })
      )
      .with('payment_declined', () => t('teamAgents.dmDeclinedTitle'))
      .with('setting_up', () => t('teamAgents.dmSetupTitle', { name: name() }))
      .exhaustive();
  const body = () =>
    match(props.state)
      .with('setup_failed', () => t('teamAgents.dmFailedBody'))
      .with('payment_declined', () =>
        t('teamAgents.paymentDeclined', { name: name() })
      )
      .with('setting_up', () => t('teamAgents.dmSetupBody'))
      .exhaustive();

  return (
    <div data-agent-dm-setup={props.state} class="flex min-h-0 grow flex-col">
      <EmptyStatePanel
        centered
        title={title()}
        description={
          <>
            {body()}
            <Show
              when={props.state === 'payment_declined' && buyAgain.problem()}
            >
              {(problem) => (
                <span class="block">
                  {buyAgainProblemText(problem(), name())}
                </span>
              )}
            </Show>
          </>
        }
        descriptionClass="text-balance"
        topSpacerClass="basis-0 mobile:basis-0 grow"
        class="min-h-0 px-6 @4xl:px-6"
      >
        <div class="flex w-full flex-col items-center gap-5 text-left">
          <Show when={props.state !== 'payment_declined'}>
            <div class="w-full max-w-xs">
              <Show
                when={computer()}
                fallback={
                  <SetupProgressList stages={stages()} elapsed={undefined} />
                }
              >
                {(bought) => (
                  <TimedSetupList computer={bought()} stages={stages()} />
                )}
              </Show>
            </div>
          </Show>
          <Show when={isAdmin()}>
            <div class="flex flex-wrap items-center justify-center gap-2">
              <Show when={props.state === 'setup_failed'}>
                <Button
                  size="sm"
                  variant="primary"
                  disabled={retry.pending()}
                  onClick={() =>
                    fireAndForget(retry.run(props.agent), 'team-agent.retry')
                  }
                >
                  {t('teamAgents.retrySetup')}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setConfirmRemove(true)}
                >
                  {t('teamAgents.remove')}
                </Button>
              </Show>
              <Show when={props.state === 'payment_declined'}>
                <Button size="sm" variant="secondary" onClick={openBilling}>
                  {t('teamAgents.updateCard')}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  disabled={buyAgain.pending()}
                  onClick={() =>
                    fireAndForget(
                      buyAgain.run(props.agent),
                      'team-agent.buy_computer'
                    )
                  }
                >
                  {t('teamAgents.tryAgain')}
                </Button>
              </Show>
            </div>
          </Show>
        </div>
      </EmptyStatePanel>
      <ConfirmDialog
        open={confirmRemove()}
        onOpenChange={setConfirmRemove}
        title={t('teamAgents.removeTitle', { name: name() })}
        tone="danger"
        confirmLabel={t('teamAgents.removeConfirm')}
        pending={remove.isPending}
        onConfirm={() =>
          remove.mutate(
            { teamId: props.agent.teamId, userId: props.agent.userId },
            {
              onSuccess: () => setConfirmRemove(false),
              onError: () =>
                toast.failure(t('teamAgents.removeFailed', { name: name() })),
            }
          )
        }
        body={t('teamAgents.removeBody')}
      />
    </div>
  );
}

/** The setup list with how long the computer's current step has taken. */
function TimedSetupList(props: {
  computer: ComputerStatus;
  stages: readonly AgentSetupStage[];
}) {
  const elapsed = useSetupElapsed(() => props.computer);
  return <SetupProgressList stages={props.stages} elapsed={elapsed()} />;
}
