import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  BAR,
  countActive,
  daysOf,
  judgeRate,
  judgeUsers,
  keptApps,
  overall,
  text,
} from './m6-readout.ts';

test('every day under the bar passes; one day over fails', () => {
  const quiet = [
    { day: '2026-11-10', bad: 1, total: 1000 },
    { day: '2026-11-11', bad: 0, total: 0 },
  ];
  const ok = judgeRate(quiet, BAR.gateway5xxPct);
  expect(ok.result).toBe('pass');
  expect(ok.rate_pct).toBeCloseTo(0.1);
  expect(ok.worst_day).toBe('2026-11-10');

  // 0.6% on one day fails even though the window is 0.03%.
  const spike = [...quiet, { day: '2026-11-12', bad: 6, total: 1000 }];
  const bad = judgeRate(
    [...spike, { day: '2026-11-13', bad: 0, total: 20000 }],
    BAR.gateway5xxPct,
  );
  expect(bad.result).toBe('fail');
  expect(bad.worst_day).toBe('2026-11-12');
  expect(bad.rate_pct ?? 1).toBeLessThan(BAR.gateway5xxPct);
});

test('exactly the bar fails: it says under', () => {
  const at = judgeRate(
    [{ day: '2026-11-10', bad: 2, total: 100 }],
    BAR.refreshFailedPct,
  );
  expect(at.result).toBe('fail');
});

test('no days is unknown, not a pass', () => {
  expect(judgeRate([], BAR.refreshFailedPct).result).toBe('unknown');
});

test('kept apps come from the catalog table', () => {
  const catalog = readFileSync(
    join(import.meta.dir, '..', 'docs', 'catalog.md'),
    'utf8',
  );
  const kept = keptApps(catalog);
  expect(kept).toContain('notion');
  expect(kept).toContain('google_drive');
  expect(kept).toContain('slack');
  expect(kept).not.toContain('google_ads');
  expect(kept).not.toContain('coda');
});

test('active users count active connections only', () => {
  const users = [
    { connections: [{ appId: 'notion', status: 'active' }] },
    { connections: [{ appId: 'coda', status: 'active' }] },
    { connections: [{ appId: 'notion', status: 'needs_reauth' }] },
    {
      connections: [
        { appId: 'notion', status: 'needs_reauth' },
        { appId: 'linear', status: 'active' },
      ],
    },
  ];
  expect(countActive(users, ['notion', 'linear'])).toEqual({ any: 3, kept: 2 });
});

test('users: unknown without a Pipedream number, then >= passes', () => {
  expect(judgeUsers(5, null)).toBe('unknown');
  expect(judgeUsers(5, 5)).toBe('pass');
  expect(judgeUsers(4, 5)).toBe('fail');
});

test('a fail beats unknown beats pass', () => {
  expect(overall(['pass', 'unknown', 'fail'])).toBe('fail');
  expect(overall(['pass', 'unknown'])).toBe('unknown');
  expect(overall(['pass', 'pass'])).toBe('pass');
});

test('days run oldest first, one per UTC day', () => {
  expect(daysOf(new Date('2026-11-09T00:00:00Z'), 3)).toEqual([
    '2026-11-09',
    '2026-11-10',
    '2026-11-11',
  ]);
});

test('the text names each number and its bar', () => {
  const rate = judgeRate([{ day: '2026-11-10', bad: 0, total: 10 }], 0.5);
  const out = text({
    stack: 'prod',
    from: '2026-11-09T00:00:00.000Z',
    to: '2026-11-16T00:00:00.000Z',
    gateway_5xx: rate,
    refresh_failures: { ...rate, bar_pct: 2 },
    users: {
      result: 'unknown',
      connect_kept_active: 1,
      connect_any_active: 1,
      summary_users: 1,
      pipedream_billed: null,
    },
    result: 'unknown',
  });
  expect(out).toContain('PASS gateway 5xx: 0.000% (0 of 10)');
  expect(out).toContain('every day under 2%');
  expect(out).toContain('UNKNOWN active users: 1 on Connect');
  expect(out).toContain('--pipedream-users');
});
