import { refreshProfilePicture } from '@core/signal/profilePicture';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  type CreateTeamAgent,
  type TeamAgent,
  type TeamAgents,
  teamAgentsClient,
  type UpdateTeamAgent,
} from '@service-auth/team-agents';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { invalidateAiBillingSummary } from '../auth';
import { userNameCache } from '../auth/user-name-cache-runtime';
import { queryClient } from '../client';
import { computerKeys } from '../computers/keys';
import { invalidateHarnesses } from '../harnesses/harnesses';
import { invalidateTeam } from '../team/teams';
import { keepNewerActivity } from './activity-order';
import { teamAgentKeys } from './keys';
import { recordAgentTelemetryId } from './telemetry-id';

const PROVISIONING_POLL_MS = 3_000;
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
type UpdateTeamAgentArgs = {
  teamId: string;
  userId: string;
  request: UpdateTeamAgent;
};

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
    // A status line pushed while the read was in flight is newer than
    // the one read: keep it (FE-49).
    queryFn: async () =>
      keepNewerActivity(
        await throwOnErr(teamAgentsClient.list),
        queryClient.getQueryData<TeamAgents>(
          teamAgentKeys.list(teamId).queryKey
        )
      ),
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

/** The team's agent teammates, oldest first; any member can read them. */
export function useTeamAgentsQuery(
  teamId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => teamAgentsQueryOptions(teamId(), enabled()));
}

async function invalidateAfterAgentChange(teamId: string) {
  // The agent is a team member with its own computer on the subscription,
  // and that computer is one of the team's harnesses. The offer it may have
  // changed reloads behind the answer, so a refusal shows at once.
  fireAndForget(
    queryClient.invalidateQueries({ queryKey: computerKeys.offer.queryKey }),
    'team-agent.add'
  );
  await Promise.all([
    queryClient.invalidateQueries({
      queryKey: teamAgentKeys.list(teamId).queryKey,
    }),
    invalidateTeam(teamId),
    queryClient.invalidateQueries({ queryKey: computerKeys.list.queryKey }),
    invalidateHarnesses(),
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
    onSuccess: (_data: void, vars: RemoveTeamAgentArgs) => {
      forgetAgent(vars.teamId, vars.userId);
      // Its account is now deactivated: read its name again, so its DM says
      // Removed at once rather than when the cached name goes stale.
      userNameCache().control(vars.userId).refetch();
    },
    onSettled: (
      _data: void | undefined,
      _error: Error | null,
      vars: RemoveTeamAgentArgs
    ) => invalidateAfterAgentChange(vars.teamId),
  }));
}

/** Replaces the agent in the team's list where it stands. */
function storeUpdatedAgent(teamId: string, agent: TeamAgent) {
  queryClient.setQueryData<TeamAgents>(
    teamAgentKeys.list(teamId).queryKey,
    (current) =>
      current && {
        agents: current.agents.map((item) =>
          item.userId === agent.userId ? agent : item
        ),
      }
  );
}

async function updateTeamAgent(vars: UpdateTeamAgentArgs) {
  return await Telemetry.span('team-agent.update', async (span) => {
    span.setAttr('team.id', vars.teamId);
    span.setAttr('team_agent.rename', vars.request.name !== undefined);
    span.setAttr('team_agent.picture', vars.request.avatarUrl !== undefined);
    span.setAttr(
      'team_agent.job_description',
      vars.request.jobDescription !== undefined
    );
    // Hashed alongside the request, which must start before any await to
    // carry this span's trace. Never rejects, so it can't mask the result.
    const recorded = recordAgentTelemetryId(span, vars.userId);
    try {
      return await throwOnErr(() =>
        teamAgentsClient.update(vars.userId, vars.request)
      );
    } catch (error) {
      span.error('Updating the agent failed');
      throw error;
    } finally {
      await recorded;
    }
  });
}

/**
 * Changes an agent teammate's name, picture or job description (team
 * admins). The answer replaces the agent in the team's list; a new name or
 * picture is read again wherever this client shows the agent (DM title,
 * mentions, member list). Other clients get a new picture live and a new name
 * when they next read names.
 */
export function useUpdateTeamAgentMutation() {
  return useMutation(() => ({
    gcTime: 0,
    retry: false,
    mutationFn: updateTeamAgent,
    onSuccess: (agent: TeamAgent, vars: UpdateTeamAgentArgs) => {
      storeUpdatedAgent(vars.teamId, agent);
      if (vars.request.name !== undefined)
        userNameCache().control(vars.userId).refetch();
      if (vars.request.avatarUrl !== undefined)
        fireAndForget(
          refreshProfilePicture(vars.userId),
          'team-agent.update.picture'
        );
      if (
        vars.request.name !== undefined ||
        vars.request.avatarUrl !== undefined
      )
        fireAndForget(invalidateTeam(vars.teamId), 'team-agent.update.team');
    },
  }));
}
