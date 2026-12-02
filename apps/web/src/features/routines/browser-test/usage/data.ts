/**
 * The scheduled-action and auth service answers the usage fixture's pages
 * read, shaped as the generated client types them. Times count back from
 * `now`, so the runs are always today's and yesterday's.
 */
import type { AiUsageSnapshot } from '../../../../lib/service-clients/service-auth/ai-billing-types';
import type {
  DayUsage,
  ExecutionRecordResponse,
  ListedRoutineUsage,
  ModelUsage,
  RoutinesUsage,
  RoutineUsageSummary,
  RoutineUsageTotal,
  RunTotal,
  RunUsage,
  ScheduledActionResponse,
  StepUsage,
  UsageTotals,
} from '../../../../lib/service-clients/service-scheduled-action/generated/schemas';

export const OWNER = 'macro|owner@example.com';
export const ROUTINE_ID = 'routine-vendor';
export const ROUTINE_NAME = 'Vendor inbox autopilot';

const SONNET = 'anthropic/claude-sonnet-5';
const HAIKU = 'anthropic/claude-haiku-4-5';

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

/** A $20 allowance: 200,000 micro-dollars is 1% of it. */
const INCLUDED_CENTS = 2000;

/** Totals for `counted` micro-dollars, with tokens in proportion. */
function spent(counted: number, calls = 1): UsageTotals {
  const micros = Math.round(counted);
  return {
    calls: Math.max(1, Math.round(calls)),
    costMicros: micros,
    countedCostMicros: micros,
    inputTokens: Math.round(micros * 1.1),
    outputTokens: Math.round(micros * 0.09),
    cacheReadTokens: Math.round(micros * 0.32),
    cacheWriteTokens: 0,
    ownKeyCostMicros: 0,
    unpricedCalls: 0,
  };
}

const iso = (time: number) => new Date(time).toISOString();

function routine(
  now: number,
  patch: Partial<ScheduledActionResponse> &
    Pick<ScheduledActionResponse, 'id' | 'name' | 'trigger' | 'task'>
): ScheduledActionResponse {
  return {
    owner: OWNER,
    kind: 'Agent',
    configuration_revision: 3,
    enabled: true,
    run_visibility: 'unlisted',
    created_at: iso(now - 60 * DAY),
    updated_at: iso(now - 2 * DAY),
    ...patch,
  };
}

const TRIAGE_SOURCE = [
  'export async function main(macro, { email }) {',
  '  const kind = await macro.ai.classify(email, ["vendor", "billing", "other"]);',
  '  if (kind === "other") return macro.skip("Not about a vendor or bill");',
  '  await email.label(kind === "billing" ? "Bills" : "Vendors");',
  '}',
].join('\n');

/** The routine the detail page shows: a code step, then Ask AI. */
export function vendorRoutine(now: number): ScheduledActionResponse {
  return routine(now, {
    id: ROUTINE_ID,
    name: ROUTINE_NAME,
    description:
      'Triages vendor and billing email: labels it, drafts replies, and schedules follow-ups.',
    trigger: {
      type: 'events',
      filters: [{ events: ['email.message_received'] }],
    },
    task: {
      steps: [
        {
          type: 'code',
          title: 'Triage the thread',
          summary: 'Labels vendor and billing mail, skips the rest',
          source: TRIAGE_SOURCE,
        },
        {
          type: 'agent',
          model: SONNET,
          instructions:
            'Read the thread and the vendor’s history. If it needs an answer, draft a short reply in my voice. If it’s a bill or a deadline, create a routine that follows up before it’s due.',
        },
      ],
    },
  });
}

/** The routines the vendor routine's runs created. */
export function createdRoutines(now: number): ScheduledActionResponse[] {
  const child = (
    id: string,
    name: string,
    trigger: ScheduledActionResponse['trigger'],
    run: string
  ) =>
    routine(now, {
      id,
      name,
      trigger,
      task: { model: SONNET, user_prompt: name, prompt: '' },
      sub_routine: { parent_id: ROUTINE_ID, created_by_run_id: run },
    });
  return [
    child(
      'routine-follow-up',
      'Follow up on invoice #4471',
      { type: 'cron', schedule: '0 0 9 * * *', timezone: 'UTC' },
      'run-invoice'
    ),
    child(
      'routine-reconcile',
      'Reconcile November statement',
      { type: 'once', at: iso(now + 3 * DAY) },
      'run-statement'
    ),
    child(
      'routine-renewal',
      'Remind me about the renewal',
      { type: 'once', at: iso(now + 35 * DAY) },
      'run-contract'
    ),
  ];
}

/** The routines list: the vendor routine beside routines that spent less. */
export function listedRoutines(now: number): ScheduledActionResponse[] {
  const daily = (hour: number) => ({
    type: 'cron' as const,
    schedule: `0 0 ${hour} * * *`,
    timezone: 'UTC',
  });
  const simple = (id: string, name: string, hour: number) =>
    routine(now, {
      id,
      name,
      trigger: daily(hour),
      task: { model: SONNET, user_prompt: name, prompt: '' },
      last_run: {
        action_id: id,
        created_at: iso(now - 3 * 60 * MINUTE),
        start_time: iso(now - 3 * 60 * MINUTE),
        end_time: iso(now - 3 * 60 * MINUTE + 40_000),
        is_success: true,
        result: {},
      },
    });
  return [
    {
      ...vendorRoutine(now),
      last_run: {
        action_id: ROUTINE_ID,
        created_at: iso(now - 20 * MINUTE),
        start_time: iso(now - 20 * MINUTE),
        end_time: iso(now - 20 * MINUTE + 38_000),
        is_success: true,
        result: {},
      },
    },
    simple('routine-briefing', 'Morning briefing', 8),
    simple('routine-digest', 'Weekly shipping digest', 7),
    simple('routine-standup', 'Standup notes to the team channel', 9),
    { ...simple('routine-quiet', 'Archive newsletters', 6), enabled: false },
  ];
}

/** What each listed routine spent in the last 30 days; quiet ones are left out. */
export function routinesUsage(ids: readonly string[], since: string) {
  const SPENT: Record<string, number> = {
    [ROUTINE_ID]: 1_280_000,
    'routine-briefing': 240_000,
    'routine-digest': 52_000,
    'routine-standup': 900,
    'routine-follow-up': 180_000,
  };
  const routines: ListedRoutineUsage[] = ids.flatMap((id) => {
    const counted = SPENT[id];
    return counted === undefined
      ? []
      : [{ routineId: id, partial: false, ...spent(counted, 12) }];
  });
  return { routines, since } satisfies RoutinesUsage;
}

type Run = {
  id: string;
  title: string;
  from?: string;
  /** Minutes before now. */
  ago: number;
  outcome: 'acted' | 'quiet' | 'failed' | 'skipped';
  /** Micro-dollars it spent, without its follow-up chat. */
  counted?: number;
  created?: { id: string; name: string }[];
};

const RUNS: Run[] = [
  {
    id: 'run-invoice',
    title: 'Invoice #4471 is overdue',
    from: 'Northwind Supply',
    ago: 20,
    outcome: 'acted',
    counted: 56_000,
    created: [{ id: 'routine-follow-up', name: 'Follow up on invoice #4471' }],
  },
  {
    id: 'run-shipping',
    title: 'Weekly shipping digest: 14 shipments',
    from: 'Harbor Freight Lines',
    ago: 42,
    outcome: 'acted',
    counted: 18_000,
  },
  {
    id: 'run-contract',
    title: 'Re: Contract renewal for 2027',
    from: 'Halden Legal',
    ago: 63,
    outcome: 'failed',
    counted: 1_000,
  },
  {
    id: 'run-lunch',
    title: 'Lunch on Friday?',
    ago: 89,
    outcome: 'skipped',
    // Its condition check.
    counted: 300,
  },
  {
    id: 'run-skip-1',
    title: 'Team offsite photos',
    ago: 122,
    outcome: 'skipped',
  },
  {
    id: 'run-skip-2',
    title: 'Your weekly summary',
    ago: 131,
    outcome: 'skipped',
  },
  { id: 'run-skip-3', title: 'Webinar reminder', ago: 140, outcome: 'skipped' },
  {
    id: 'run-statement',
    title: 'November statement',
    from: 'First Harbor Bank',
    ago: 26 * 60,
    outcome: 'acted',
    counted: 40_000,
    created: [
      { id: 'routine-reconcile', name: 'Reconcile November statement' },
    ],
  },
  {
    id: 'run-ooo',
    title: 'Out of office: back Dec 2',
    from: 'Harbor Freight Lines',
    ago: 30 * 60,
    outcome: 'quiet',
    counted: 1_500,
  },
  {
    id: 'run-price',
    title: 'Northwind Q1 price change',
    from: 'Northwind Supply',
    ago: 7 * 24 * 60,
    outcome: 'acted',
    counted: 52_000,
  },
  {
    id: 'run-halden',
    title: 'Halden master services agreement, redlines',
    from: 'Halden Legal',
    ago: 13 * 24 * 60,
    outcome: 'acted',
    counted: 122_000,
  },
];

/** The run's agent session, which names it in the run list. */
export const RUN_SESSIONS: Record<string, string> = Object.fromEntries(
  RUNS.filter((run) => run.outcome === 'acted' || run.outcome === 'quiet').map(
    (run) => [`session-${run.id}`, run.title]
  )
);

function record(now: number, run: Run): ExecutionRecordResponse {
  const start = now - run.ago * MINUTE;
  const started_by = {
    kind: 'event',
    event: 'email.message_received',
    entity_id: `thread-${run.id}`,
    item: { kind: 'email', title: run.title, from: run.from ?? null },
  };
  const base = {
    id: run.id,
    action_id: ROUTINE_ID,
    created_at: iso(start),
    start_time: iso(start),
    end_time: iso(start + 38_000),
  };
  if (run.outcome === 'skipped')
    return {
      ...base,
      end_time: base.start_time,
      is_success: true,
      result: {
        version: 1,
        configuration_revision: 3,
        condition: { status: 'not_met', probability: 0.12 },
        run: { at: iso(start), started_by },
      },
    };
  const triage = {
    path: '0',
    kind: 'code',
    duration_ms: 1800,
    calls: [
      {
        operation: 'ai.classify',
        label: 'Classified the thread',
        status: 'completed',
        started_ms: 0,
        duration_ms: 900,
      },
      {
        operation: 'email.label',
        label: 'Labeled the thread Vendors',
        write: true,
        status: run.outcome === 'failed' ? 'failed' : 'completed',
        started_ms: 950,
        duration_ms: 300,
      },
    ],
    tally: { reads: 1, writes: 1, failed: run.outcome === 'failed' ? 1 : 0 },
    ...(run.outcome === 'failed' ? { error: 'HubSpot isn’t connected' } : {}),
  };
  const reply = {
    path: '1',
    kind: 'agent',
    duration_ms: 36_000,
    reply:
      run.outcome === 'quiet'
        ? 'Nothing to answer: an automatic reply.'
        : 'Drafted a reply confirming the payment goes out on Friday’s run, and set a one-time routine that checks it was received.',
    tool_calls: 9,
    changes: run.outcome === 'quiet' ? 0 : 2,
  };
  return {
    ...base,
    is_success: run.outcome !== 'failed',
    resource_id: run.outcome === 'failed' ? undefined : `session-${run.id}`,
    result: {
      version: 1,
      configuration_revision: 3,
      ...(run.outcome === 'failed'
        ? { error: 'HubSpot isn’t connected' }
        : { resource: { type: 'agent', id: `session-${run.id}` } }),
      run: { at: iso(start), started_by },
      steps: run.outcome === 'failed' ? [triage] : [triage, reply],
    },
    ...(run.created ? { created: run.created } : {}),
  };
}

export function history(now: number): ExecutionRecordResponse[] {
  return RUNS.map((run) => record(now, run));
}

/** Each asked run's usage: Haiku in its code step, Sonnet in Ask AI. */
export function runUsage(ids: readonly string[]): RunUsage[] {
  return RUNS.filter(
    (run) => ids.includes(run.id) && run.counted !== undefined
  ).map((run) => {
    const counted = run.counted ?? 0;
    if (run.outcome === 'skipped')
      return {
        runId: run.id,
        partial: false,
        total: spent(counted, 1),
        followUp: spent(0, 0),
        parts: [
          {
            ...spent(counted, 1),
            feature: 'routine',
            model: HAIKU,
            source: 'condition' as const,
            step: null,
          },
        ],
      };
    const code = run.outcome === 'failed' ? counted : Math.round(counted * 0.1);
    const askAi = counted - code;
    return {
      runId: run.id,
      partial: false,
      total: spent(counted, run.outcome === 'failed' ? 1 : 4),
      followUp: run.id === 'run-invoice' ? spent(8_000) : spent(0, 0),
      parts: [
        ...(askAi > 0
          ? [
              {
                ...spent(askAi),
                feature: 'routine',
                model: SONNET,
                source: 'ask_ai' as const,
                step: null,
              },
            ]
          : []),
        {
          ...spent(code, 3),
          feature: 'routine',
          model: HAIKU,
          source: 'code' as const,
          step: 0,
        },
      ],
    };
  });
}

/** Spread `total` over `days` days by a fixed rough pattern. */
function spread(total: number, days: number): number[] {
  const weights = Array.from(
    { length: days },
    (_, index) => 0.3 + ((index * 37) % 11) / 10 + (index % 7 === 3 ? 1.2 : 0)
  );
  const sum = weights.reduce((a, b) => a + b, 0);
  return weights.map((weight) => (total * weight) / sum);
}

/**
 * What the vendor routine and the routines it created spent from `from` to
 * `to`: in the last 30 days 6.4% of the allowance, Ask AI 3.9%, code 1.1%
 * and the routines it created 1.4%; shorter windows spend less.
 */
export function usageSummary(
  now: number,
  from: string | null,
  to: string | null
): RoutineUsageSummary {
  const end = to ? Date.parse(to) : now;
  // All reads half a year, long enough that the chart draws weeks.
  const start = from ? Date.parse(from) : now - 180 * DAY;
  // Whole days, so a window that ends now counts today: rounding made the
  // 30 days 29 before noon.
  const days = Math.max(1, Math.ceil((end - start) / DAY));
  const scale = days / 30;
  const askAi = 780_000 * scale;
  const code = 220_000 * scale;
  const webSearch = 40_000 * scale;
  const created = { follow: 180_000, reconcile: 60_000, gone: 40_000 };
  const createdTotal =
    (created.follow + created.reconcile + created.gone) * scale;
  const total = askAi + code + createdTotal;
  const dayRows: DayUsage[] = [];
  const askDays = spread(askAi, days);
  const codeDays = spread(code, days).reverse();
  const createdDays = spread(createdTotal, days).map((value, index) =>
    index % 5 === 1 ? value * 1.6 : value * 0.85
  );
  for (let index = 0; index < days; index++) {
    const day = new Date(start + index * DAY + DAY / 2)
      .toISOString()
      .slice(0, 10);
    dayRows.push(
      { day, direct: true, source: 'ask_ai', ...spent(askDays[index] ?? 0) },
      { day, direct: true, source: 'code', ...spent(codeDays[index] ?? 0) },
      {
        day,
        direct: false,
        source: 'ask_ai',
        ...spent(createdDays[index] ?? 0),
      }
    );
  }
  const steps: StepUsage[] = [
    {
      routineId: ROUTINE_ID,
      source: 'code',
      step: 0,
      runs: Math.round(214 * scale),
      ...spent(code, 3 * 214 * scale),
    },
    {
      routineId: ROUTINE_ID,
      source: 'ask_ai',
      step: null,
      runs: Math.round(61 * scale),
      ...spent(askAi, 61 * scale),
    },
    {
      routineId: 'routine-follow-up',
      source: 'ask_ai',
      step: null,
      runs: Math.round(22 * scale) || 1,
      ...spent(created.follow * scale),
    },
    {
      routineId: 'routine-reconcile',
      source: 'ask_ai',
      step: null,
      runs: 1,
      ...spent(created.reconcile * scale),
    },
  ];
  const models: ModelUsage[] = [
    {
      feature: 'routine',
      model: SONNET,
      ...spent(askAi - webSearch + createdTotal * 0.8),
    },
    { feature: 'routine', model: HAIKU, ...spent(code + createdTotal * 0.2) },
    {
      feature: 'web_search',
      model: 'web_search',
      ...spent(webSearch, 41 * scale),
    },
  ];
  const routines: RoutineUsageTotal[] = [
    { routineId: ROUTINE_ID, ...spent(askAi + code) },
    { routineId: 'routine-follow-up', ...spent(created.follow * scale) },
    { routineId: 'routine-reconcile', ...spent(created.reconcile * scale) },
    // A routine it created that has since been deleted.
    { routineId: 'routine-gone', ...spent(created.gone * scale) },
  ];
  const runs: RunTotal[] = RUNS.filter(
    (run) => run.counted && now - run.ago * MINUTE >= start
  )
    .sort((a, b) => (b.counted ?? 0) - (a.counted ?? 0))
    .map((run) => ({ runId: run.id, ...spent(run.counted ?? 0) }));
  return {
    from: new Date(start).toISOString(),
    to: new Date(end).toISOString(),
    total: spent(total),
    routines,
    steps,
    models,
    days: dayRows,
    runs,
    runsTruncated: false,
    shortened: false,
    partial: false,
  };
}

/** The viewer's plan: a $20 monthly allowance, its cycle begun on the 1st. */
export function billingSummary(now: number): AiUsageSnapshot {
  const date = new Date(now);
  const start = new Date(date.getFullYear(), date.getMonth(), 1);
  const end = new Date(date.getFullYear(), date.getMonth() + 1, 1);
  return {
    tier: 'premium',
    unlimited: false,
    payer: OWNER,
    can_manage_billing: true,
    seats: 1,
    period_start: start.toISOString(),
    period_end: end.toISOString(),
    included_cents: INCLUDED_CENTS,
    used_cents: 900,
    credits_consumed_cents: 0,
    credit_balance_cents: 0,
    overage_enabled: false,
    overage_limit_cents: 0,
    overage_charged_cents: 0,
    overage_suspended: false,
    uncovered_cents: 0,
    remaining_cents: INCLUDED_CENTS - 900,
  };
}
