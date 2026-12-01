import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type CreateTeamAgent,
  type TeamAgent,
  type TeamAgents,
  teamAgentsClient,
} from '@service-auth/team-agents';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { invalidateAiBillingSummary } from '../auth';
import { queryClient } from '../client';
import { computerKeys } from '../computers/keys';
import { invalidateTeam } from '../team/teams';
import { teamAgentKeys } from './keys';
import { recordAgentTelemetryId } from './telemetry-id';

const PROVISIONING_POLL_MS = 3_000;
const HOSTS_POLL_MS = 15_000;
/**
 * How often a settled agent is checked again: its computer can stop
 * answering, or recover from a failure, with nothing on this client to cue a
 * refetch.
 */
const SETTLED_POLL_MS = 30_000;

type CreateTeamAgentArgs = {
  teamId: string;
  request: CreateTeamAgent;
  /** The Add flow's span, so the invite joins its trace across the await. */
  parentSpan?: Span;
};
type RemoveTeamAgentArgs = { teamId: string; userId: string };

/**
 * Polls fast while an agent's computer is being set up, the agent is
 * starting, or its computer is unhealthy and coming back by itself; slowly
 * while any agent could still change on its own; not at all once every agent
 * is released.
 */
export function teamAgentsPollInterval(
  agents: readonly TeamAgent[] | undefined
): number | false {
  const moving = agents?.some(
    (agent) =>
      agent.status === 'provisioning' ||
      agent.status === 'starting' ||
      agent.status === 'unhealthy'
  );
  if (moving) return PROVISIONING_POLL_MS;
  const live = agents?.some((agent) => agent.status !== 'released');
  return live ? SETTLED_POLL_MS : false;
}

// Cached callbacks outlive the hooks; keep hook scope out of these closures.
function teamAgentsQueryOptions(teamId: string, enabled: boolean) {
  return queryOptions({
    queryKey: teamAgentKeys.list(teamId).queryKey,
    enabled: enabled && !!teamId,
    queryFn: () => throwOnErr(teamAgentsClient.list),
    reconcile: 'userId',
    refetchInterval: (query) =>
      thrownResultErrorHasCode(query.state.error, 'UNAUTHORIZED')
        ? false
        : teamAgentsPollInterval(query.state.data?.agents),
  });
}

/**
 * The team's agent teammates read now, bypassing the cache's freshness, for
 * a caller waiting on one of them; the list query shows the same answer.
 */
export async function fetchTeamAgents(teamId: string): Promise<TeamAgents> {
  return await queryClient.fetchQuery({
    ...teamAgentsQueryOptions(teamId, true),
    staleTime: 0,
  });
}

async function readTeammateHosts() {
  return await Telemetry.span('team-agent.hosts', async (span) => {
    const result = await teamAgentsClient.hosts();
    if (result.isOk()) {
      span.setAttr('hosts.count', result.value.hosts.length);
      return result.value.hosts;
    }
    // Not enabled for this admin: only a Macro computer is offered.
    if (result.error.some((error) => error.code === 'FORBIDDEN')) {
      span.setAttr('hosts.enabled', false);
      return [];
    }
    // Anything else is a failure the dialog shows, with Try again.
    span.error("Couldn't read the admin's machines");
    return (await throwOnErr(() => Promise.resolve(result))).hosts;
  });
}

function teammateHostsQueryOptions(teamId: string) {
  return queryOptions({
    queryKey: teamAgentKeys.hosts(teamId).queryKey,
    enabled: !!teamId,
    retry: false,
    refetchInterval: HOSTS_POLL_MS,
    queryFn: readTeammateHosts,
  });
}

/**
 * The admin's own machines that could run an agent, for the Invite dialog.
 * Empty when running agents on one's own machine isn't enabled, so the
 * dialog offers only a Macro computer. Polled while open: a machine's
 * report changes as its engine starts or its disk fills.
 */
export function useTeammateHostsQuery(teamId: Accessor<string>) {
  return useQuery(() => teammateHostsQueryOptions(teamId()));
}

/** The team's agent teammates, oldest first; any member can read them. */
export function useTeamAgentsQuery(
  teamId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => teamAgentsQueryOptions(teamId(), enabled()));
}

async function invalidateAfterAgentChange(teamId: string) {
  // The agent is a team member with its own computer on the subscription.
  await Promise.all([
    queryClient.invalidateQueries({
      queryKey: teamAgentKeys.list(teamId).queryKey,
    }),
    invalidateTeam(teamId),
    queryClient.invalidateQueries({ queryKey: computerKeys.list.queryKey }),
    queryClient.invalidateQueries({ queryKey: computerKeys.offers.queryKey }),
    invalidateAiBillingSummary(),
  ]);
}

function storeCreatedAgent(teamId: string, agent: TeamAgent) {
  queryClient.setQueryData<TeamAgents>(
    teamAgentKeys.list(teamId).queryKey,
    (current) => ({
      agents: [
        ...(current?.agents ?? []).filter(
          (item) => item.userId !== agent.userId
        ),
        agent,
      ],
    })
  );
}

function forgetAgent(teamId: string, userId: string) {
  queryClient.setQueryData<TeamAgents>(
    teamAgentKeys.list(teamId).queryKey,
    (current) =>
      current && {
        agents: current.agents.filter((agent) => agent.userId !== userId),
      }
  );
}

async function createTeamAgent(vars: CreateTeamAgentArgs) {
  const invite = (span: Span) => inviteTeamAgent(vars, span);
  if (vars.parentSpan)
    return await vars.parentSpan.span('team-agent.invite', invite);
  return await Telemetry.span('team-agent.invite', invite);
}

async function inviteTeamAgent(vars: CreateTeamAgentArgs, span: Span) {
  span.setAttr('team.id', vars.teamId);
  if (vars.request.size) span.setAttr('computer.size', vars.request.size);
  if (vars.request.voice) span.setAttr('voice.model', vars.request.voice);
  let agent: TeamAgent;
  try {
    agent = await throwOnErr(() => teamAgentsClient.create(vars.request));
  } catch (error) {
    span.error('Agent invitation failed');
    throw error;
  }
  if (agent.computerId) span.setAttr('computer.id', agent.computerId);
  // Never rejects, so a failed digest can't fail the invite.
  await recordAgentTelemetryId(span, agent.userId);
  return agent;
}

export function useCreateTeamAgentMutation() {
  return useMutation(() => ({
    gcTime: 0,
    retry: false,
    mutationFn: createTeamAgent,
    onSuccess: (agent: TeamAgent, vars: CreateTeamAgentArgs) =>
      storeCreatedAgent(vars.teamId, agent),
    onSettled: (
      _agent: TeamAgent | undefined,
      _error: Error | null,
      vars: CreateTeamAgentArgs
    ) => invalidateAfterAgentChange(vars.teamId),
  }));
}

async function removeTeamAgent(vars: RemoveTeamAgentArgs) {
  return await Telemetry.span('team-agent.remove', async (span) => {
    span.setAttr('team.id', vars.teamId);
    // Hashed alongside the request, which must start before any await to
    // carry this span's trace. Never rejects, so it can't mask the result.
    const recorded = recordAgentTelemetryId(span, vars.userId);
    try {
      await throwOnErr(() => teamAgentsClient.remove(vars.userId));
    } finally {
      await recorded;
    }
  });
}

export function useRemoveTeamAgentMutation() {
  return useMutation(() => ({
    gcTime: 0,
    retry: false,
    mutationFn: removeTeamAgent,
    onSuccess: (_data: void, vars: RemoveTeamAgentArgs) =>
      forgetAgent(vars.teamId, vars.userId),
    onSettled: (
      _data: void | undefined,
      _error: Error | null,
      vars: RemoveTeamAgentArgs
    ) => invalidateAfterAgentChange(vars.teamId),
  }));
}
