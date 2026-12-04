import { afterEach, expect, test } from 'bun:test';
import type {
  OwnerTimeZone,
  TeamAgentOwnCosts,
} from '../generated/auth/types.gen';
import { Macro } from '../src/macro';

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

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
  const requests: Request[] = [];
  globalThis.fetch = (async (input) => {
    requests.push(input instanceof Request ? input : new Request(input));
    return new Response(JSON.stringify(costs), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }) as typeof fetch;
  const macro = new Macro({
    auth: { type: 'user', token: 'agent-key' },
    hosts: { auth: 'https://auth.example.test' },
  });

  expect(await macro.me.agentUsage()).toEqual({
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
  expect(requests.map(({ method, url }) => `${method} ${url}`)).toEqual([
    'GET https://auth.example.test/team_agents/me/costs',
  ]);
});

test("an agent teammate reads its owner's time zone, and none while Macro knows none", async () => {
  const answers: OwnerTimeZone[] = [
    { timeZone: { timeZone: 'America/New_York', source: 'setting' } },
    { timeZone: null },
  ];
  const requests: Request[] = [];
  globalThis.fetch = (async (input) => {
    requests.push(input instanceof Request ? input : new Request(input));
    return new Response(JSON.stringify(answers[requests.length - 1]), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }) as typeof fetch;
  const macro = new Macro({
    auth: { type: 'user', token: 'agent-key' },
    hosts: { auth: 'https://auth.example.test' },
  });

  expect(await macro.me.ownerTimeZone()).toEqual({
    timeZone: 'America/New_York',
    source: 'setting',
  });
  expect(await macro.me.ownerTimeZone()).toBeUndefined();
  expect(requests.map(({ method, url }) => `${method} ${url}`)).toEqual([
    'GET https://auth.example.test/team_agents/me/owner_time_zone',
    'GET https://auth.example.test/team_agents/me/owner_time_zone',
  ]);
});
