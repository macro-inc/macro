import type { TeamAgentActivity, TeamAgents } from '@service-auth/team-agents';

/**
 * Whether `next` may replace `current`: pushes and list reads can arrive out
 * of order, so an older line never replaces a newer one. A `next` whose `at`
 * doesn't parse is never newer; a `current` whose `at` doesn't parse always
 * is older, so one bad timestamp can't block every later line.
 */
export function isNotOlderActivity(
  next: TeamAgentActivity | null,
  current: TeamAgentActivity | null | undefined
): boolean {
  if (!next || !current) return true;
  const nextAt = Date.parse(next.at);
  if (Number.isNaN(nextAt)) return false;
  const currentAt = Date.parse(current.at);
  if (Number.isNaN(currentAt)) return true;
  return nextAt >= currentAt;
}

/**
 * A fresh read of the team's agents, keeping each status line the cache
 * already holds when it is newer than the one read (a push that landed
 * while the read was in flight, or a read that lags the write). A read
 * without a line keeps the cached one: only a push clears a line.
 */
export function keepNewerActivity(
  read: TeamAgents,
  cached: TeamAgents | undefined
): TeamAgents {
  if (!cached) return read;
  return {
    agents: read.agents.map((agent) => {
      const known = cached.agents.find(
        (item) => item.userId === agent.userId
      )?.activity;
      if (!known) return agent;
      if (agent.activity && isNotOlderActivity(agent.activity, known))
        return agent;
      return { ...agent, activity: known };
    }),
  };
}
