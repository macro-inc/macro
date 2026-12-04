// An agent teammate without the team queries. `?agent=offline` (default):
// its computer is offline; `working` / `long` / `idle`: it runs, with that
// status line.
import type { TeamAgentActivity } from '@service-auth/team-agents';
import { match } from 'ts-pattern';
import { AGENT } from './dm';

export * from '../../../settings/primitives/team-agent-status';

const scenario = new URLSearchParams(location.search).get('agent');

const activity = match(scenario)
  .returnType<TeamAgentActivity | undefined>()
  .with('working', () => ({
    line: 'Solving the CAPTCHA on the sign-in page…',
    kind: 'working',
    at: '2026-12-01T10:00:00Z',
  }))
  .with('long', () => ({
    line: 'Comparing the quarterly vendor invoices against the purchase orders',
    kind: 'working',
    at: '2026-12-01T10:00:00Z',
  }))
  .with('idle', () => ({
    line: 'Next: Weekly report, Monday 9:00',
    kind: 'idle',
    at: '2026-12-01T10:00:00Z',
  }))
  .otherwise(() => undefined);

export function useTeamAgentStatus(userId: () => string | undefined) {
  const agent = () => (userId() === AGENT ? { userId: AGENT } : undefined);
  return {
    agent,
    state: () => {
      if (!agent()) return undefined;
      return activity ? ('running' as const) : ('offline' as const);
    },
    activity: () => (agent() ? activity : undefined),
  };
}
