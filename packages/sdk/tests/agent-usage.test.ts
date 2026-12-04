import { expect, test } from 'bun:test';
import type { TeamAgentOwnCosts } from '../generated/auth/types.gen';
import { MeNamespace } from '../src/entities/me/namespace';
import type { MacroClient } from '../src/utils/client';

test('an agent teammate reads what it cost lately from its own costs', async () => {
  const costs: TeamAgentOwnCosts = {
    currency: 'usd',
    today: { since: '2026-12-04', modelCostCents: 100, countedCostCents: 100 },
    last7Days: {
      since: '2026-11-28',
      modelCostCents: 350,
      countedCostCents: 100,
    },
    last30Days: {
      since: '2026-11-05',
      modelCostCents: 750,
      countedCostCents: 500,
    },
    days: [
      { date: '2026-12-03', modelCostCents: 0 },
      { date: '2026-12-04', modelCostCents: 100 },
    ],
  };
  let asked = 0;
  const client = {
    auth: {
      getOwnTeamAgentCosts: async () => {
        asked += 1;
        return { data: costs };
      },
    },
  } as unknown as MacroClient;

  expect(await new MeNamespace(client).agentUsage()).toEqual({
    today: { since: '2026-12-04', modelCostCents: 100, countedCostCents: 100 },
    last7Days: {
      since: '2026-11-28',
      modelCostCents: 350,
      countedCostCents: 100,
    },
    last30Days: {
      since: '2026-11-05',
      modelCostCents: 750,
      countedCostCents: 500,
    },
    days: [
      { date: '2026-12-03', modelCostCents: 0 },
      { date: '2026-12-04', modelCostCents: 100 },
    ],
  });
  expect(asked).toBe(1);
});
