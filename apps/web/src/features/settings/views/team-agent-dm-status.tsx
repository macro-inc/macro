import {
  type PriorityCollapser,
  useRegisterPriorityCollapseItem,
} from '@app/components/priority-collapse/createPriorityCollapser';
import { t } from '@app/lib/i18n';
import { getDisplayName, isDeactivatedAccount, tryMacroId } from '@core/user';
import { createBefore } from '@core/util/before';
import { fireAndForget } from '@core/util/fireAndForget';
import Microphone from '@icon/system/regular/microphone.svg';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import { useComputersQuery } from '@queries/computers/computers';
import { useIsTeamAdmin } from '@queries/team/teams';
import { useTeamAgentActivityUpdates } from '@queries/team-agents/activity';
import type { ComputerStatus } from '@service-auth/computers';
import type { TeamAgent, TeamAgentActivity } from '@service-auth/team-agents';
import { Button, cn, Spinner } from '@ui';
import { EmptyStatePanel } from '@ui/components/EmptyStatePanel';
import {
  createSignal,
  type JSX,
  Match,
  type ParentProps,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { SetupProgressList } from '../computers/components/setup-progress-header';
import { useSetupElapsed } from '../computers/primitives/setup-elapsed';
import {
  type AgentSetupStage,
  agentSetupStages,
  type TeamAgentRunState,
  teamAgentComputer,
} from '../core/team-agent-setup';
import type { CloneBrainAgent } from '../primitives/clone-brain';
import {
  useDmAgentAccount,
  useRetryTeamAgentSetup,
  useTeamAgentStatus,
} from '../primitives/team-agent-status';
import { RemoveTeamAgentDialog } from './remove-team-agent';

/**
 * The agent teammate `userId` names, when the viewer is an admin or owner of
 * its team and so may clone its brain; nothing for anyone else.
 */
export function useCloneBrainAgent(
  userId: () => string | undefined
): () => CloneBrainAgent | undefined {
  const status = useTeamAgentStatus(userId);
  const isAdmin = useIsTeamAdmin();
  return () => {
    const agent = status.agent();
    if (!agent || !isAdmin()) return undefined;
    return { userId: agent.userId, name: agent.name };
  };
}

/** {@link useCloneBrainAgent} for the other side of a DM. */
export function useDmCloneBrainAgent(
  channelId: () => string
): () => CloneBrainAgent | undefined {
  return useCloneBrainAgent(useDmAgentAccount(channelId));
}

export type NotRunning = Exclude<TeamAgentRunState, 'running'>;

/** What a DM says about its agent: not running, or removed from the team. */
export type DmAgentState = NotRunning | 'removed';

/** Whether the agent account `userId` was removed from its team. */
function isRemovedAgent(userId: string | undefined): userId is string {
  return !!userId && isDeactivatedAccount(tryMacroId(userId));
}

/**
 * The state worth showing for the agent account `userId`, which `status`
 * reads, if any: removed when its account is deactivated.
 */
function dmAgentState(
  userId: string | undefined,
  status: ReturnType<typeof useTeamAgentStatus>
): DmAgentState | undefined {
  if (isRemovedAgent(userId)) return 'removed';
  const state = status.state();
  return state === undefined || state === 'running' ? undefined : state;
}

function bannerText(state: NotRunning, name: string): string {
  return match(state)
    .with('setting_up', () => t('teamAgents.dmSettingUp', { name }))
    .with('setup_failed', () => t('teamAgents.dmSetupFailed', { name }))
    .with('offline', () => t('teamAgents.dmOffline', { name }))
    .with('not_running', () => t('teamAgents.dmNotRunning', { name }))
    .exhaustive();
}

function chipText(state: DmAgentState): string {
  return match(state)
    .with('setting_up', () => t('teamAgents.statusProvisioning'))
    .with('setup_failed', () => t('teamAgents.statusSetupFailed'))
    .with('offline', () => t('teamAgents.statusOffline'))
    .with('not_running', () => t('teamAgents.statusNotRunning'))
    .with('removed', () => t('teamAgents.statusRemoved'))
    .exhaustive();
}

/**
 * Above the composer in a DM with an agent teammate that isn't running: what
 * to expect from a message sent now. Messages still send; owners and admins
 * can retry a failed setup from here. A removed teammate's DM has no
 * composer; `TeamAgentDmComposer` says so in its place.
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
  const state = (): NotRunning | undefined => {
    const current = dmAgentState(props.userId, status);
    if (current === 'removed') return undefined;
    // An empty DM's setup panel says it instead.
    if (props.setupShown && setupPanelState(current)) return undefined;
    return current;
  };

  return (
    <Show when={state()}>
      {(current) => (
        <div class="mb-2 flex w-full justify-center touch:px-(--mobile-chrome-gutter) touch:pointer-events-auto">
          <div
            role="status"
            data-agent-dm-status={current()}
            class="macro-message-width flex w-full min-w-0 items-center gap-2.5 rounded-2xl border border-edge-muted bg-panel px-3 py-2.5 text-sm text-ink"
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
            <span class="min-w-0 flex-1">
              {bannerText(current(), status.agent()?.name ?? '')}
            </span>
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
 * The composer of a DM, given as children: in a 1:1 DM with an agent
 * teammate that was removed from the team, a note in its place, since the
 * conversation stays to read but nothing sent reaches the agent.
 */
export function TeamAgentDmComposer(props: ParentProps<{ channelId: string }>) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return (
    <RemovedTeamAgentGate userId={agentUserId()}>
      {props.children}
    </RemovedTeamAgentGate>
  );
}

/** The composer, or the note for the agent account `userId` once removed. */
export function RemovedTeamAgentGate(
  props: ParentProps<{ userId: string | undefined }>
) {
  const removed = () =>
    isRemovedAgent(props.userId) ? props.userId : undefined;

  return (
    <Show when={removed()} fallback={props.children}>
      {(userId) => (
        <p
          role="status"
          data-agent-dm-removed=""
          class="macro-message-width w-full min-w-0 rounded-2xl border border-edge-muted bg-panel px-3 py-2.5 text-center text-sm text-ink-muted"
        >
          {t('teamAgents.dmRemoved', {
            name: getDisplayName(tryMacroId(userId())),
          })}
        </p>
      )}
    </Show>
  );
}

/**
 * The chip in a DM's header with an agent teammate: why it isn't running,
 * or, while it runs, what it is doing. Given the header's `collapser`, it
 * gives up its label for a dot before the agent's name would be truncated.
 */
export function TeamAgentDmStatusChip(props: {
  channelId: string;
  collapser?: PriorityCollapser;
}) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return (
    <Show when={agentUserId()}>
      {(userId) => {
        // The gateway pushes the line to people with this DM open.
        useTeamAgentActivityUpdates();
        return (
          <TeamAgentStatusChip userId={userId()} collapser={props.collapser} />
        );
      }}
    </Show>
  );
}

/**
 * On touch, where the header has no room for the chip: the running agent's
 * status line under its name, as a second, muted line of the title.
 */
export function TeamAgentDmActivityLine(props: { channelId: string }) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return (
    <Show when={agentUserId()}>
      {(userId) => {
        useTeamAgentActivityUpdates();
        const status = useTeamAgentStatus(() => userId());
        const activity = () =>
          status.state() === 'running' ? status.activity() : undefined;
        return (
          <Show when={activity()}>
            {(current) => {
              const listening = createBefore(() => current().listeningUntil);
              return (
                <span
                  data-agent-dm-activity={current().kind}
                  class="flex min-w-0 max-w-full items-center gap-1 text-xs font-normal text-ink-muted"
                >
                  <Show
                    when={listening()}
                    fallback={<ActivityDot kind={current().kind} />}
                  >
                    <Microphone
                      aria-hidden="true"
                      data-agent-listening
                      class="size-3.5 shrink-0 text-failure"
                    />
                  </Show>
                  <span class="truncate">
                    {listening()
                      ? t('teamAgents.activityListening', {
                          line: current().line,
                        })
                      : current().line}
                  </span>
                </span>
              );
            }}
          </Show>
        );
      }}
    </Show>
  );
}

/** A pulsing dot while the agent works, a still one when it is idle. */
function ActivityDot(props: { kind: TeamAgentActivity['kind'] }) {
  return (
    <span
      aria-hidden="true"
      class={cn(
        'size-1.5 shrink-0 rounded-full',
        props.kind === 'working'
          ? 'bg-success motion-safe:animate-pulse'
          : 'bg-ink-extra-muted'
      )}
    />
  );
}

/** The chip for the agent teammate `userId` names; nothing for anyone else. */
export function TeamAgentStatusChip(props: {
  userId: string | undefined;
  collapser?: PriorityCollapser;
}) {
  const status = useTeamAgentStatus(() => props.userId);
  const state = () => dmAgentState(props.userId, status);
  const activity = () =>
    status.state() === 'running' ? status.activity() : undefined;

  return (
    <Switch>
      <Match when={state()}>
        {(current) => (
          <TeamAgentRunStateChip
            state={current()}
            collapser={props.collapser}
          />
        )}
      </Match>
      <Match when={activity()}>
        {(current) => (
          <TeamAgentActivityChip
            activity={current()}
            collapser={props.collapser}
          />
        )}
      </Match>
    </Switch>
  );
}

/**
 * The chip's frame. Registered with the collapser only while it shows, so
 * an empty slot never collapses; compact, it is a dot with its label as
 * the tooltip.
 */
function StatusChip(props: {
  collapser: PriorityCollapser | undefined;
  label: string;
  /**
   * The label gives up room as the header runs out, cut with an ellipsis
   * (a status line); its full text is the tooltip.
   */
  shrinks?: boolean;
  marker: JSX.Element;
  attributes: Record<`data-${string}`, string>;
}) {
  // A chip that shrinks gives up width instead of collapsing to its dot.
  const compact =
    props.collapser && !props.shrinks
      ? useRegisterPriorityCollapseItem(props.collapser, {
          id: 'team-agent-status',
          priority: 2,
        })
      : () => false;

  return (
    <span
      {...props.attributes}
      data-compact={compact() ? '' : undefined}
      title={compact() || props.shrinks ? props.label : undefined}
      class={cn(
        'inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border border-edge-muted py-0.5 text-xs text-ink-muted',
        // Gives up width before anything beside it (the title, the tabs).
        props.shrinks && !compact() ? 'min-w-0 shrink-[1000]' : 'shrink-0',
        compact() ? 'h-5 px-1.5' : 'px-2'
      )}
    >
      {props.marker}
      <span
        classList={{
          'sr-only': compact(),
          'min-w-0 truncate': props.shrinks && !compact(),
        }}
      >
        {props.label}
      </span>
    </span>
  );
}

/** The chip itself, for a state that is not `running`. */
export function TeamAgentRunStateChip(props: {
  state: DmAgentState;
  collapser: PriorityCollapser | undefined;
}) {
  return (
    <StatusChip
      collapser={props.collapser}
      label={chipText(props.state)}
      attributes={{ 'data-agent-dm-chip': props.state }}
      marker={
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
      }
    />
  );
}

/**
 * While the agent runs: its status line, in the server's words (text, never
 * markup), with a pulsing dot while it works and a still one when idle.
 */
export function TeamAgentActivityChip(props: {
  activity: TeamAgentActivity;
  collapser: PriorityCollapser | undefined;
}) {
  const listening = createBefore(() => props.activity.listeningUntil);
  return (
    <StatusChip
      collapser={props.collapser}
      label={
        listening()
          ? t('teamAgents.activityListening', { line: props.activity.line })
          : props.activity.line
      }
      shrinks
      attributes={{
        'data-agent-dm-chip': 'activity',
        'data-activity-kind': props.activity.kind,
      }}
      marker={
        <Show
          when={listening()}
          fallback={<ActivityDot kind={props.activity.kind} />}
        >
          <Microphone
            aria-hidden="true"
            data-agent-listening
            class="size-3.5 shrink-0 text-failure"
          />
        </Show>
      }
    />
  );
}

/** The states an empty DM's setup panel shows in place of the banner. */
type SetupPanelState = Extract<NotRunning, 'setting_up' | 'setup_failed'>;

function setupPanelState(
  state: DmAgentState | undefined
): SetupPanelState | undefined {
  if (!state) return undefined;
  return match(state)
    .returnType<SetupPanelState | undefined>()
    .with('setting_up', 'setup_failed', (shown) => shown)
    .with('offline', 'not_running', 'removed', () => undefined)
    .exhaustive();
}

/**
 * The middle of an empty DM with an agent teammate that is being added:
 * its setup steps until it says hello, or a failed setup, with Retry and
 * Remove agent for owners and admins. Nothing once it is running.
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
    const state = setupPanelState(dmAgentState(props.userId, status));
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
  const [confirmRemove, setConfirmRemove] = createSignal(false);
  // Any member can read the team's computers; the step needs the agent's.
  const computers = useComputersQuery(() => !!props.agent.computerId);
  const computer = () =>
    teamAgentComputer(
      props.agent,
      computers.isPending ? undefined : computers.data
    );
  const stages = () => agentSetupStages(props.agent, computer());
  const name = () => props.agent.name;

  const title = () =>
    match(props.state)
      .with('setup_failed', () =>
        t('teamAgents.dmFailedTitle', { name: name() })
      )
      .with('setting_up', () => t('teamAgents.dmSetupTitle', { name: name() }))
      .exhaustive();
  const body = () =>
    match(props.state)
      .with('setup_failed', () => t('teamAgents.dmFailedBody'))
      .with('setting_up', () => t('teamAgents.dmSetupBody'))
      .exhaustive();

  return (
    <div data-agent-dm-setup={props.state} class="flex min-h-0 grow flex-col">
      <EmptyStatePanel
        centered
        title={title()}
        description={body()}
        descriptionClass="text-balance"
        topSpacerClass="basis-0 mobile:basis-0 grow"
        class="min-h-0 px-6 @4xl:px-6"
      >
        <div class="flex w-full flex-col items-center gap-5 text-left">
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
            </div>
          </Show>
        </div>
      </EmptyStatePanel>
      <RemoveTeamAgentDialog
        agent={confirmRemove() ? props.agent : undefined}
        onClose={() => setConfirmRemove(false)}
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
