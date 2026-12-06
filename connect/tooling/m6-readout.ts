// M6's gate, read today: for one stack, over the last 7 full UTC days, the
// gateway 5xx rate, the token refresh failure rate, and Macro's active users
// on Connect, each against the bar in connect/docs/roadmap.md M6.
// connect/docs/testing.md "M6 readout" has the how and the why.
//
//   export CONNECT_CUSTOMER_KEY=...   # Macro's customer key on that stack; never on a command line
//   bun connect/tooling/m6-readout.ts --stack prod [--pipedream-users N] [--days 7] [--json]
//
// Read only: CloudWatch describe-alarms and get-metric-data, and GETs on
// Connect's customer API. It prints counts, never a user id.

import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

export const BAR = { gateway5xxPct: 0.5, refreshFailedPct: 2 };

// connect/: Connect's documents live beside its tooling.
const connectDir = join(import.meta.dir, '..');
const URLS: Record<string, string> = {
  prod: 'https://connect.macro.com',
  dev: 'https://connect.dev.macro.com',
};

export type Result = 'pass' | 'fail' | 'unknown';

export type Day = { day: string; bad: number; total: number };

export type RateCheck = {
  result: Result;
  bar_pct: number;
  rate_pct: number | null;
  bad: number;
  total: number;
  worst_day: string | null;
  worst_day_pct: number | null;
  days: Day[];
};

export type UsersCheck = {
  result: Result;
  connect_kept_active: number;
  connect_any_active: number;
  summary_users: number;
  pipedream_billed: number | null;
};

export type Readout = {
  stack: string;
  from: string;
  to: string;
  gateway_5xx: RateCheck;
  refresh_failures: RateCheck;
  users: UsersCheck;
  result: Result;
};

const pct = (bad: number, total: number) =>
  total > 0 ? (100 * bad) / total : 0;

/** Judges daily counts against a bar: every day must be under it. A day with
 * no traffic is 0%. The whole window's rate is reported beside it. */
export function judgeRate(days: Day[], barPct: number): RateCheck {
  const bad = days.reduce((n, d) => n + d.bad, 0);
  const total = days.reduce((n, d) => n + d.total, 0);
  let worst: Day | null = null;
  for (const d of days)
    if (!worst || pct(d.bad, d.total) > pct(worst.bad, worst.total)) worst = d;
  const worstPct = worst ? pct(worst.bad, worst.total) : null;
  return {
    result:
      days.length === 0 ? 'unknown' : (worstPct ?? 0) < barPct ? 'pass' : 'fail',
    bar_pct: barPct,
    rate_pct: days.length === 0 ? null : pct(bad, total),
    bad,
    total,
    worst_day: worst?.day ?? null,
    worst_day_pct: worstPct,
    days,
  };
}

/** The kept apps: the rows marked `keep` in connect/docs/catalog.md's keep-or-cut
 * table, the one list of them. */
export function keptApps(catalog: string): string[] {
  const start = catalog.indexOf('## Keep or cut');
  if (start < 0) throw new Error('connect/docs/catalog.md has no Keep or cut section');
  const rest = catalog.slice(start + 1);
  const section = rest.slice(0, rest.search(/^## /m) >>> 0);
  const lines = section.split('\n').filter((l) => l.startsWith('|'));
  const header = (lines[0] ?? '').split('|').map((c) => c.trim());
  const app = header.indexOf('App');
  const decision = header.indexOf('Decision');
  if (app < 0 || decision < 0)
    throw new Error('keep-or-cut table needs App and Decision columns');
  return lines
    .slice(2)
    .map((l) => l.split('|').map((c) => c.trim()))
    .filter((cells) => cells[decision] === 'keep')
    .map((cells) => cells[app]);
}

export type ListedUser = {
  connections: { appId: string; status: string }[];
};

/** Users with an active connection: to any app, and to a kept app. */
export function countActive(users: ListedUser[], kept: string[]) {
  const keep = new Set(kept);
  let any = 0;
  let inKept = 0;
  for (const u of users) {
    const active = u.connections.filter((c) => c.status === 'active');
    if (active.length > 0) any++;
    if (active.some((c) => keep.has(c.appId))) inKept++;
  }
  return { any, kept: inKept };
}

export function judgeUsers(
  keptActive: number,
  pipedream: number | null,
): Result {
  if (pipedream === null) return 'unknown';
  return keptActive >= pipedream ? 'pass' : 'fail';
}

export function overall(results: Result[]): Result {
  if (results.includes('fail')) return 'fail';
  if (results.includes('unknown')) return 'unknown';
  return 'pass';
}

type MetricStat = {
  Metric: {
    Namespace: string;
    MetricName: string;
    Dimensions?: { Name: string; Value: string }[];
  };
};
type AlarmQuery = { Id: string; MetricStat?: MetricStat };

function aws(args: string[]): unknown {
  const out = spawnSync('aws', [...args, '--output', 'json'], {
    encoding: 'utf8',
  });
  if (out.status !== 0)
    throw new Error(`aws ${args.slice(0, 2).join(' ')}: ${out.stderr.trim()}`);
  return JSON.parse(out.stdout);
}

/** Daily sums of each metric an alarm reads, keyed by the alarm's query id.
 * The alarm (infra/stacks/macro-connect/alerts.ts) is the one definition of what is counted. */
function alarmSums(
  alarm: string,
  from: Date,
  to: Date,
): Map<string, Map<string, number>> {
  const found = aws([
    'cloudwatch',
    'describe-alarms',
    '--alarm-names',
    alarm,
  ]) as { MetricAlarms: { Metrics: AlarmQuery[] }[] };
  const queries = found.MetricAlarms[0]?.Metrics.filter((m) => m.MetricStat);
  if (!queries?.length) throw new Error(`no alarm ${alarm}`);
  const data = aws([
    'cloudwatch',
    'get-metric-data',
    '--start-time',
    from.toISOString(),
    '--end-time',
    to.toISOString(),
    '--metric-data-queries',
    JSON.stringify(
      queries.map((q) => ({
        Id: q.Id,
        MetricStat: {
          Metric: q.MetricStat?.Metric,
          Period: 86400,
          Stat: 'Sum',
        },
        ReturnData: true,
      })),
    ),
  ]) as {
    MetricDataResults: { Id: string; Timestamps: string[]; Values: number[] }[];
  };
  const sums = new Map<string, Map<string, number>>();
  for (const r of data.MetricDataResults) {
    const byDay = new Map<string, number>();
    r.Timestamps.forEach((t, i) => {
      byDay.set(t.slice(0, 10), r.Values[i] ?? 0);
    });
    sums.set(r.Id, byDay);
  }
  return sums;
}

export function daysOf(from: Date, count: number): string[] {
  return Array.from({ length: count }, (_, i) =>
    new Date(from.getTime() + i * 86_400_000).toISOString().slice(0, 10),
  );
}

async function get<T>(base: string, key: string, path: string): Promise<T> {
  const res = await fetch(base + path, {
    headers: { authorization: `Bearer ${key}` },
  });
  if (!res.ok) throw new Error(`GET ${path.split('?')[0]}: ${res.status}`);
  return (await res.json()) as T;
}

async function main() {
  const args = process.argv.slice(2);
  let stack = '';
  let pipedream: number | null = null;
  let count = 7;
  let json = false;
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === '--stack') stack = args[++i] ?? '';
    else if (arg === '--pipedream-users') pipedream = Number(args[++i]);
    else if (arg === '--days') count = Number(args[++i]);
    else if (arg === '--json') json = true;
    else throw new Error(`unknown argument ${arg}`);
  }
  const base = URLS[stack];
  if (!base) throw new Error('--stack takes dev or prod');
  if (pipedream !== null && !(Number.isInteger(pipedream) && pipedream >= 0))
    throw new Error('--pipedream-users takes a whole number');
  if (!(Number.isInteger(count) && count > 0))
    throw new Error('--days takes a whole number');
  const key = process.env.CONNECT_CUSTOMER_KEY;
  if (!key)
    throw new Error(`set CONNECT_CUSTOMER_KEY (Macro's customer key on ${stack})`);

  const to = new Date();
  to.setUTCHours(0, 0, 0, 0);
  const from = new Date(to.getTime() - count * 86_400_000);
  const days = daysOf(from, count);
  const name = `macro-connect-${stack}`;

  const alb = alarmSums(`${name}-5xx-rate`, from, to);
  const at = (id: string, day: string, sums = alb) =>
    sums.get(id)?.get(day) ?? 0;
  const gateway = judgeRate(
    days.map((day) => ({
      day,
      bad: at('target5xx', day) + at('elb5xx', day),
      total: at('requests', day) + at('elb5xx', day),
    })),
    BAR.gateway5xxPct,
  );
  const refresh = alarmSums(`${name}-refresh-failures`, from, to);
  const refreshes = judgeRate(
    days.map((day) => ({
      day,
      bad: at('failed', day, refresh),
      total: at('ok', day, refresh) + at('failed', day, refresh),
    })),
    BAR.refreshFailedPct,
  );

  const summary = await get<{ users: number }>(
    base,
    key,
    '/v1/connections/summary',
  );
  const users: ListedUser[] = [];
  let cursor: string | null = null;
  do {
    const page: { items: ListedUser[]; nextCursor: string | null } =
      await get(
        base,
        key,
        `/v1/users?status=active&limit=500${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`,
      );
    users.push(...page.items);
    cursor = page.nextCursor;
  } while (cursor);
  const kept = keptApps(readFileSync(join(connectDir, 'docs', 'catalog.md'), 'utf8'));
  const active = countActive(users, kept);
  const usersCheck: UsersCheck = {
    result: judgeUsers(active.kept, pipedream),
    connect_kept_active: active.kept,
    connect_any_active: active.any,
    summary_users: summary.users,
    pipedream_billed: pipedream,
  };

  const readout: Readout = {
    stack,
    from: from.toISOString(),
    to: to.toISOString(),
    gateway_5xx: gateway,
    refresh_failures: refreshes,
    users: usersCheck,
    result: overall([gateway.result, refreshes.result, usersCheck.result]),
  };
  console.log(json ? JSON.stringify(readout) : text(readout));
  process.exit(readout.result === 'pass' ? 0 : 1);
}

const fmt = (n: number | null) => (n === null ? 'n/a' : `${n.toFixed(3)}%`);

function rateLine(label: string, c: RateCheck): string {
  const worst =
    c.worst_day === null ? '' : `, worst day ${c.worst_day} ${fmt(c.worst_day_pct)}`;
  return `${c.result.toUpperCase()} ${label}: ${fmt(c.rate_pct)} (${c.bad} of ${c.total})${worst}; bar: every day under ${c.bar_pct}%`;
}

export function text(r: Readout): string {
  const u = r.users;
  const pd =
    u.pipedream_billed === null
      ? "Pipedream's billed active users not given (--pipedream-users)"
      : `Pipedream bills ${u.pipedream_billed}`;
  return [
    `M6 readout, ${r.stack}, ${r.from.slice(0, 10)} to ${r.to.slice(0, 10)} (${r.gateway_5xx.days.length} full UTC days)`,
    rateLine('gateway 5xx', r.gateway_5xx),
    rateLine('refresh failures', r.refresh_failures),
    `${u.result.toUpperCase()} active users: ${u.connect_kept_active} on Connect with an active kept-app connection (${u.connect_any_active} with any, summary ${u.summary_users}); ${pd}; bar: Connect >= Pipedream`,
    `${r.result.toUpperCase()} M6 numbers`,
  ].join('\n');
}

if (import.meta.main) {
  main().catch((error) => {
    console.error(`m6-readout: ${(error as Error).message}`);
    process.exit(2);
  });
}
