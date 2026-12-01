import {
  type PriorityCollapser,
  useRegisterPriorityCollapseItem,
} from '@app/components/priority-collapse/createPriorityCollapser';
import { t } from '@app/lib/i18n';
import { useChannelParticipants } from '@channel/use-channel-participants';
import { useUserId } from '@core/context/user';
import { isAgentAccount, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import WarningCircleIcon from '@icon/system/regular/warning-circle.svg';
import { useIsTeamAdmin } from '@queries/team/teams';
import { useTeamAgentActivityUpdates } from '@queries/team-agents/activity';
import type { TeamAgentActivity } from '@service-auth/team-agents';
import { Button, cn, Spinner } from '@ui';
import { type JSX, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import type { TeamAgentRunState } from '../core/team-agent-setup';
import {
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
    .with('offline', () => t('teamAgents.dmOffline', { name }))
    .with('not_running', () => t('teamAgents.dmNotRunning', { name }))
    .exhaustive();
}

function chipText(state: NotRunning): string {
  return match(state)
    .with('setting_up', () => t('teamAgents.statusProvisioning'))
    .with('setup_failed', () => t('teamAgents.statusSetupFailed'))
    .with('offline', () => t('teamAgents.statusOffline'))
    .with('not_running', () => t('teamAgents.statusNotRunning'))
    .exhaustive();
}

/**
 * Above the composer in a DM with an agent teammate that isn't running:
 * what to expect from a message sent now. Messages still send; owners and
 * admins can retry a failed setup from here.
 */
export function TeamAgentDmBanner(props: { channelId: string }) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  return <TeamAgentStatusBanner userId={agentUserId()} />;
}

/** The banner for the agent teammate `userId` names; nothing for anyone else. */
export function TeamAgentStatusBanner(props: { userId: string | undefined }) {
  const status = useTeamAgentStatus(() => props.userId);
  const isAdmin = useIsTeamAdmin();
  const retry = useRetryTeamAgentSetup();
  const state = () => notRunning(status.state());

  return (
    <Show when={status.agent() && state()}>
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
 * The chip in a DM's header with an agent teammate: why it isn't running,
 * or, while it runs, what it is doing. Given the header's `collapser`, it
 * gives up its label for a dot before the agent's name would be truncated.
 */
export function TeamAgentDmStatusChip(props: {
  channelId: string;
  collapser?: PriorityCollapser;
}) {
  const agentUserId = useDmAgentAccount(() => props.channelId);
  // The gateway pushes the line to people with this DM open.
  useTeamAgentActivityUpdates();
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
  const activity = () =>
    status.state() === 'running' ? status.activity() : undefined;

  return (
    <Switch>
      <Match when={status.agent() && state()}>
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
  /** The full label as a tooltip even when not compact: it may be cut. */
  alwaysTitled?: boolean;
  marker: JSX.Element;
  attributes: Record<`data-${string}`, string>;
}) {
  const compact = props.collapser
    ? useRegisterPriorityCollapseItem(props.collapser, {
        id: 'team-agent-status',
        priority: 2,
      })
    : () => false;

  return (
    <span
      {...props.attributes}
      data-compact={compact() ? '' : undefined}
      title={compact() || props.alwaysTitled ? props.label : undefined}
      class={cn(
        'inline-flex min-w-0 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full border border-edge-muted py-0.5 text-xs text-ink-muted',
        compact() ? 'h-5 px-1.5' : 'px-2'
      )}
    >
      {props.marker}
      <span class="max-w-64 truncate" classList={{ 'sr-only': compact() }}>
        {props.label}
      </span>
    </span>
  );
}

/** The chip itself, for a state that is not `running`. */
export function TeamAgentRunStateChip(props: {
  state: NotRunning;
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
  return (
    <StatusChip
      collapser={props.collapser}
      label={props.activity.line}
      alwaysTitled
      attributes={{
        'data-agent-dm-chip': 'activity',
        'data-activity-kind': props.activity.kind,
      }}
      marker={
        <span
          aria-hidden="true"
          class={cn(
            'size-1.5 shrink-0 rounded-full',
            props.activity.kind === 'working'
              ? 'bg-success motion-safe:animate-pulse'
              : 'bg-ink-extra-muted'
          )}
        />
      }
    />
  );
}
