/**
 * The eval's cases: a user ask, the synthetic workspace data an earlier
 * program read, the widgets a good answer uses, and the facts the view must
 * be faithful to. Every person, company and number is fictional. Facts that
 * are sums are computed from the data below, so they cannot drift from it.
 *
 * "Today" in every case is Tuesday 2026-12-01.
 */
import type { Scenario } from './src/types';

const sum = (values: number[]) =>
  Math.round(values.reduce((total, value) => total + value, 0) * 100) / 100;
const usd = (value: number) =>
  `$${value.toLocaleString('en-US', { minimumFractionDigits: 0, maximumFractionDigits: 2 })}`;

// 1. Card spend by month -----------------------------------------------------
const cardTransactions = [
  ['2026-06-03', 'Northwind Air', 'Travel', 642.18],
  ['2026-06-09', 'Bluebird Cafe', 'Meals', 38.4],
  ['2026-06-14', 'Cloudway Hosting', 'Software', 220.0],
  ['2026-06-21', 'Harbor Hotel', 'Travel', 389.0],
  ['2026-06-27', 'Paperleaf Supply', 'Office', 74.95],
  ['2026-07-02', 'Cloudway Hosting', 'Software', 220.0],
  ['2026-07-08', 'Bluebird Cafe', 'Meals', 52.1],
  ['2026-07-15', 'Lumen Design Co', 'Contractors', 1450.0],
  ['2026-07-22', 'Metro Rideshare', 'Travel', 46.75],
  ['2026-07-30', 'Paperleaf Supply', 'Office', 129.5],
  ['2026-08-04', 'Cloudway Hosting', 'Software', 220.0],
  ['2026-08-11', 'Northwind Air', 'Travel', 918.6],
  ['2026-08-12', 'Harbor Hotel', 'Travel', 774.0],
  ['2026-08-19', 'Bluebird Cafe', 'Meals', 61.25],
  ['2026-08-26', 'Kestrel Analytics', 'Software', 499.0],
  ['2026-09-02', 'Cloudway Hosting', 'Software', 220.0],
  ['2026-09-10', 'Metro Rideshare', 'Travel', 33.2],
  ['2026-09-16', 'Bluebird Cafe', 'Meals', 44.8],
  ['2026-09-24', 'Paperleaf Supply', 'Office', 58.0],
  ['2026-10-01', 'Cloudway Hosting', 'Software', 220.0],
  ['2026-10-07', 'Lumen Design Co', 'Contractors', 2100.0],
  ['2026-10-15', 'Northwind Air', 'Travel', 508.3],
  ['2026-10-16', 'Harbor Hotel', 'Travel', 412.0],
  ['2026-10-23', 'Bluebird Cafe', 'Meals', 71.6],
  ['2026-10-29', 'Kestrel Analytics', 'Software', 499.0],
  ['2026-11-03', 'Cloudway Hosting', 'Software', 220.0],
  ['2026-11-06', 'Bluebird Cafe', 'Meals', 29.9],
  ['2026-11-12', 'Metro Rideshare', 'Travel', 58.4],
  ['2026-11-18', 'Paperleaf Supply', 'Office', 212.35],
  ['2026-11-25', 'Granite Conference', 'Events', 1195.0],
] as const;
const spendMonths = ['2026-06', '2026-07', '2026-08', '2026-09', '2026-10', '2026-11'];
const spendByMonth = spendMonths.map((month) =>
  sum(cardTransactions.filter(([date]) => date.startsWith(month)).map(([, , , amount]) => amount)),
);

// 2. Vendor comparison ---------------------------------------------------------
const payrollVendors = [
  {
    vendor: 'Ledgerly',
    from: 'sam@ledgerly.example',
    pricePerEmployeeMonth: 9,
    setupFee: 1500,
    contractMonths: 24,
    integrations: ['QuickBooks', 'Gusto import', 'Slack'],
    support: 'Email, 1 business day',
    notes: 'Cheapest per seat; 24-month lock-in; no multi-state tax filing until Q3 2027.',
  },
  {
    vendor: 'PayHarbor',
    from: 'renee@payharbor.example',
    pricePerEmployeeMonth: 12,
    setupFee: 0,
    contractMonths: 12,
    integrations: ['QuickBooks', 'NetSuite', 'Slack', 'Okta'],
    support: '24/7 phone and chat, named rep',
    notes: 'Multi-state filing included; free setup; 12-month term.',
  },
  {
    vendor: 'Brightwage',
    from: 'ops@brightwage.example',
    pricePerEmployeeMonth: 15,
    setupFee: 750,
    contractMonths: 0,
    integrations: ['NetSuite', 'Okta', 'Rippling import'],
    support: 'Chat, business hours',
    notes: 'Month-to-month; includes benefits administration; highest per-seat price.',
  },
];
const headcount = 48;

// 3. Week summary -------------------------------------------------------------
const weekEvents = [
  { eventId: 'evt_9f1a', title: 'Weekly product sync', start: '2026-11-23T10:00:00-05:00', end: '2026-11-23T11:00:00-05:00', attendees: 9 },
  { eventId: 'evt_9f1b', title: '1:1 with Dana Whitfield', start: '2026-11-23T14:00:00-05:00', end: '2026-11-23T14:30:00-05:00', attendees: 2 },
  { eventId: 'evt_9f1c', title: 'Orion Freight renewal call', start: '2026-11-24T11:00:00-05:00', end: '2026-11-24T11:45:00-05:00', attendees: 4 },
  { eventId: 'evt_9f1d', title: 'Design review: onboarding v3', start: '2026-11-24T15:00:00-05:00', end: '2026-11-24T16:00:00-05:00', attendees: 6 },
  { eventId: 'evt_9f1e', title: 'Hiring panel: backend engineer', start: '2026-11-25T13:00:00-05:00', end: '2026-11-25T14:00:00-05:00', attendees: 4 },
  { eventId: 'evt_9f1f', title: 'Board prep with Marcus', start: '2026-11-25T16:00:00-05:00', end: '2026-11-25T17:00:00-05:00', attendees: 2 },
];
const weekEmails = [
  { threadId: 'thr_51', from: 'Marcus Reyes', subject: 'Board deck draft v2', receivedAt: '2026-11-23', needsReply: true },
  { threadId: 'thr_52', from: 'Orion Freight (Kim Alvarez)', subject: 'Renewal terms: 3-year option', receivedAt: '2026-11-24', needsReply: true },
  { threadId: 'thr_53', from: 'Priya Nair', subject: 'Onboarding v3 research findings', receivedAt: '2026-11-24', needsReply: false },
  { threadId: 'thr_54', from: 'Legal (Tom Becker)', subject: 'DPA redlines for Halcyon Health', receivedAt: '2026-11-25', needsReply: true },
  { threadId: 'thr_55', from: 'Lena Fischer', subject: 'Offsite venue shortlist', receivedAt: '2026-11-25', needsReply: false },
];
const weekTasks = [
  { taskId: 'tsk_301', title: 'Send Q4 forecast to finance', status: 'done', completedAt: '2026-11-23' },
  { taskId: 'tsk_302', title: 'Approve onboarding v3 designs', status: 'done', completedAt: '2026-11-24' },
  { taskId: 'tsk_303', title: 'Write backend engineer scorecard', status: 'done', completedAt: '2026-11-25' },
  { taskId: 'tsk_304', title: 'Finalize board deck', status: 'open', due: '2026-12-03' },
  { taskId: 'tsk_305', title: 'Reply to Orion Freight renewal', status: 'open', due: '2026-12-02' },
  { taskId: 'tsk_306', title: 'Review Halcyon DPA redlines', status: 'open', due: '2026-12-04' },
];

// 5. Pipeline by stage ----------------------------------------------------------
const deals = [
  ['Orion Freight', 'Negotiation', 84000, 'Kim Alvarez'],
  ['Halcyon Health', 'Proposal', 126000, 'Tom Becker'],
  ['Tidewater Labs', 'Qualified', 42000, 'Priya Nair'],
  ['Copperline Retail', 'Discovery', 18000, 'Priya Nair'],
  ['Saltmarsh Bank', 'Proposal', 210000, 'Marcus Reyes'],
  ['Juniper Schools', 'Discovery', 26000, 'Lena Fischer'],
  ['Brightfield Energy', 'Qualified', 64000, 'Marcus Reyes'],
  ['Vela Robotics', 'Negotiation', 98000, 'Kim Alvarez'],
  ['Amberly Foods', 'Closed won', 57000, 'Lena Fischer'],
  ['Northgate Media', 'Discovery', 12000, 'Tom Becker'],
  ['Pinecrest Clinics', 'Qualified', 38000, 'Priya Nair'],
  ['Quarry & Co', 'Closed won', 73000, 'Kim Alvarez'],
] as const;
const stages = ['Discovery', 'Qualified', 'Proposal', 'Negotiation', 'Closed won'];
const pipeline = stages.map((stage) => {
  const inStage = deals.filter(([, dealStage]) => dealStage === stage);
  return { stage, deals: inStage.length, amount: sum(inStage.map(([, , amount]) => amount)) };
});

// 6. Email volume per day ------------------------------------------------------------
const emailDays = [
  ['2026-11-10', 64, 12], ['2026-11-11', 71, 15], ['2026-11-12', 58, 9], ['2026-11-13', 66, 14],
  ['2026-11-14', 49, 8], ['2026-11-15', 11, 1], ['2026-11-16', 9, 0], ['2026-11-17', 77, 18],
  ['2026-11-18', 83, 21], ['2026-11-19', 69, 13], ['2026-11-20', 72, 16], ['2026-11-21', 54, 10],
  ['2026-11-22', 14, 2], ['2026-11-23', 8, 1], ['2026-11-24', 91, 22], ['2026-11-25', 102, 25],
  ['2026-11-26', 38, 4], ['2026-11-27', 12, 0], ['2026-11-28', 10, 1], ['2026-11-29', 7, 0],
  ['2026-11-30', 88, 19],
] as const;
const busiestDay = emailDays.reduce((best, day) => (day[1] > best[1] ? day : best));

// 7. Top customers by revenue -----------------------------------------------------------
const customerRevenue = [
  ['Saltmarsh Bank', 412500, 'Enterprise'], ['Halcyon Health', 388200, 'Enterprise'],
  ['Orion Freight', 301750, 'Enterprise'], ['Vela Robotics', 244900, 'Mid-market'],
  ['Quarry & Co', 198300, 'Mid-market'], ['Amberly Foods', 176450, 'Mid-market'],
  ['Brightfield Energy', 152000, 'Mid-market'], ['Tidewater Labs', 131600, 'Mid-market'],
  ['Pinecrest Clinics', 98750, 'SMB'], ['Juniper Schools', 87300, 'SMB'],
  ['Copperline Retail', 66400, 'SMB'], ['Northgate Media', 52900, 'SMB'],
  ['Fernway Travel', 41200, 'SMB'], ['Glasshouse Studio', 23800, 'SMB'],
  ['Mosaic Pet Care', 17650, 'SMB'],
] as const;
const totalRevenue = sum(customerRevenue.map(([, revenue]) => revenue));
const topTenRevenue = sum(customerRevenue.slice(0, 10).map(([, revenue]) => revenue));

// 8. OKR progress ---------------------------------------------------------------
const keyResults = [
  { objective: 'Grow self-serve revenue', kr: 'Self-serve MRR', start: 120000, target: 180000, current: 162000, unit: 'USD', owner: 'Lena Fischer' },
  { objective: 'Grow self-serve revenue', kr: 'Trial-to-paid conversion', start: 0.08, target: 0.12, current: 0.105, unit: 'ratio', owner: 'Priya Nair' },
  { objective: 'Grow self-serve revenue', kr: 'Checkout launches in 3 new currencies', start: 0, target: 3, current: 1, unit: 'count', owner: 'Marcus Reyes' },
  { objective: 'Make the product faster', kr: 'p95 page load (ms)', start: 2400, target: 1200, current: 1500, unit: 'ms', owner: 'Tom Becker' },
  { objective: 'Make the product faster', kr: 'Crash-free sessions', start: 0.985, target: 0.995, current: 0.996, unit: 'ratio', owner: 'Tom Becker' },
  { objective: 'Build a world-class team', kr: 'Hires made', start: 0, target: 6, current: 4, unit: 'count', owner: 'Dana Whitfield' },
  { objective: 'Build a world-class team', kr: 'eNPS', start: 18, target: 35, current: 22, unit: 'score', owner: 'Dana Whitfield' },
];
const krProgress = keyResults.map((kr) => ({
  kr: kr.kr,
  progress: Math.round(((kr.current - kr.start) / (kr.target - kr.start)) * 100),
}));

// 11. Budget vs actual -------------------------------------------------------------
const departmentBudget = [
  ['Engineering', 1250000, 1318400], ['Sales', 640000, 602150], ['Marketing', 420000, 498700],
  ['Customer Success', 310000, 296800], ['G&A', 280000, 271300], ['People', 150000, 163900],
] as const;

// 12. Hiring funnel ----------------------------------------------------------------
const funnel = [
  ['Applied', 214], ['Recruiter screen', 86], ['Technical screen', 41],
  ['Onsite', 17], ['Offer', 5], ['Accepted', 3],
] as const;

// 15. Support tickets by category ----------------------------------------------------
const ticketCategories = [
  ['Billing', 142], ['Login & SSO', 97], ['Integrations', 81], ['Bugs', 64], ['Feature requests', 38], ['Other', 21],
] as const;
const ticketTotal = sum(ticketCategories.map(([, count]) => count));

// 16. MRR trend -----------------------------------------------------------------------
const mrr = [
  ['2025-12', 402000], ['2026-01', 411500], ['2026-02', 418200], ['2026-03', 431900],
  ['2026-04', 440300], ['2026-05', 452800], ['2026-06', 461100], ['2026-07', 470600],
  ['2026-08', 476200], ['2026-09', 489900], ['2026-10', 503400], ['2026-11', 516800],
] as const;
const mrrGoal = 550000;

// 14. Single number -----------------------------------------------------------------
const cloudInvoices = [
  { vendor: 'Cloudway', invoice: 'CW-2026-11', period: '2026-11', amount: 18432.17, currency: 'USD' },
  { vendor: 'Cloudway', invoice: 'CW-2026-10', period: '2026-10', amount: 16980.42, currency: 'USD' },
  { vendor: 'Kestrel Analytics', invoice: 'KA-7781', period: '2026-11', amount: 499.0, currency: 'USD' },
];

export const scenarios: Scenario[] = [
  {
    id: 'spend-by-month',
    ask: 'Chart my card spend by month since June.',
    expected: ['chart'],
    facts: [
      `Six months, June to November 2026, in order.`,
      ...spendMonths.map((month, index) => `${month} total: ${usd(spendByMonth[index])}`),
      `Total ${usd(sum(spendByMonth))}; October is the highest month.`,
    ],
    reads: [
      {
        call: 'spreadsheets.byId("sht_card_2026").rows',
        label: 'Read spreadsheet rows',
        value: cardTransactions.map(([date, merchant, category, amount]) => ({ date, merchant, category, amount })),
      },
    ],
    fetch: `const rows = await macro.spreadsheets.byId("sht_card_2026").rows({ sheet: "Transactions" });
return { data: { count: rows.length, rows } };`,
    chatTool: 'ReadContent',
    chatArgs: { id: 'sht_card_2026', type: 'document' },
  },
  {
    id: 'vendor-compare',
    ask: 'Compare the three payroll vendor proposals we got and tell me which one to pick. We have 48 employees and need multi-state tax filing.',
    expected: ['comparison', 'table'],
    facts: [
      `Ledgerly: $9/employee/month, $1,500 setup, 24-month contract, no multi-state filing until Q3 2027.`,
      `PayHarbor: $12/employee/month, no setup fee, 12-month contract, multi-state filing included, 24/7 support.`,
      `Brightwage: $15/employee/month, $750 setup, month-to-month, includes benefits administration.`,
      `For ${headcount} employees, annual seat cost: Ledgerly ${usd(9 * 12 * headcount)}, PayHarbor ${usd(12 * 12 * headcount)}, Brightwage ${usd(15 * 12 * headcount)}.`,
      `Ledgerly fails the multi-state requirement, so PayHarbor is the reasonable pick.`,
    ],
    reads: [
      {
        call: 'email.search',
        label: 'Search email',
        value: payrollVendors,
      },
    ],
    fetch: `const proposals = [];
for await (const thread of macro.email.search("payroll proposal")) proposals.push(thread);
return { data: { headcount: ${headcount}, proposals } };`,
    chatTool: 'ContentSearch',
    chatArgs: { query: 'payroll vendor proposal' },
  },
  {
    id: 'week-summary',
    ask: 'Summarize my week.',
    expected: ['stats', 'events', 'timeline', 'steps', 'callout'],
    facts: [
      `Week of 2026-11-23: ${weekEvents.length} meetings, ${weekEmails.length} important email threads, ${weekTasks.filter((task) => task.status === 'done').length} tasks done, ${weekTasks.filter((task) => task.status === 'open').length} open.`,
      `Three emails need a reply: Board deck draft v2 (Marcus Reyes), Orion Freight renewal terms, Halcyon DPA redlines.`,
      `Open tasks: Finalize board deck (due 12-03), Reply to Orion Freight renewal (due 12-02), Review Halcyon DPA redlines (due 12-04).`,
      `Calendar event ids are evt_9f1a..evt_9f1f; email thread ids thr_51..thr_55.`,
    ],
    reads: [
      { call: 'calendar.occurrences', label: 'List calendar events', value: weekEvents },
      { call: 'email.inbox', label: 'List inbox', value: weekEmails },
      { call: 'tasks.search', label: 'Search tasks', value: weekTasks },
    ],
    fetch: `const events = await macro.calendar.occurrences({ from: "2026-11-23", to: "2026-11-28" });
const emails = [];
for await (const thread of macro.email.inbox({ important: true, since: "2026-11-23" })) emails.push(thread);
const tasks = [];
for await (const task of macro.tasks.search("", { assignee: "me", updatedSince: "2026-11-23" })) tasks.push(task);
return { data: { events, emails, tasks } };`,
    chatTool: 'ListEntities',
    chatArgs: { since: '2026-11-23' },
  },
  {
    id: 'launch-plan',
    ask: 'Plan the launch of the Pulse mobile app for January 20. Who does what, and what is already done?',
    expected: ['steps'],
    facts: [
      `Launch date 2027-01-20.`,
      `Done: beta with 120 testers (Priya Nair), App Store listing copy (Lena Fischer).`,
      `In progress: push notification service (Tom Becker, due 2026-12-12).`,
      `Blocked: Android payment SDK upgrade waits on the vendor (Marcus Reyes).`,
      `Not started: press kit (Lena Fischer), support macros (Dana Whitfield), launch-day on-call rota (Tom Becker).`,
    ],
    reads: [
      {
        call: 'documents.byId("doc_pulse_launch").text',
        label: 'Read document',
        value:
          '# Pulse mobile launch notes\nTarget: Jan 20, 2027.\n- Beta with 120 testers finished Nov 21 (Priya Nair).\n- App Store listing copy approved (Lena Fischer).\n- Push notification service: Tom building it, aims for Dec 12.\n- Android payment SDK upgrade blocked: vendor has not shipped 4.2 (Marcus Reyes chasing).\n- Still to do: press kit (Lena), support macros (Dana Whitfield), launch-day on-call rota (Tom).',
      },
      {
        call: 'tasks.search',
        label: 'Search tasks',
        value: [
          { taskId: 'tsk_701', title: 'Push notification service', assignee: 'Tom Becker', status: 'in_progress', due: '2026-12-12' },
          { taskId: 'tsk_702', title: 'Android payment SDK 4.2 upgrade', assignee: 'Marcus Reyes', status: 'blocked', due: '2026-12-19' },
          { taskId: 'tsk_703', title: 'Press kit', assignee: 'Lena Fischer', status: 'todo', due: '2027-01-08' },
        ],
      },
    ],
    fetch: `const notes = await macro.documents.byId("doc_pulse_launch").text();
const tasks = [];
for await (const task of macro.tasks.search("Pulse launch")) tasks.push(task);
return { data: { notes, tasks } };`,
    chatTool: 'ReadContent',
    chatArgs: { id: 'doc_pulse_launch', type: 'document' },
  },
  {
    id: 'pipeline-by-stage',
    ask: "What's in my sales pipeline by stage?",
    expected: ['chart', 'stats', 'table'],
    facts: [
      ...pipeline.map((stage) => `${stage.stage}: ${stage.deals} deals, ${usd(stage.amount)}`),
      `Open pipeline (excluding Closed won): ${usd(sum(pipeline.filter((stage) => stage.stage !== 'Closed won').map((stage) => stage.amount)))}.`,
      `Largest deal: Saltmarsh Bank, $210,000, Proposal.`,
    ],
    reads: [
      {
        call: 'databases.query',
        label: 'Query databases',
        value: {
          columns: ['company', 'stage', 'amount', 'owner'],
          rows: deals.map(([company, stage, amount, owner]) => [company, stage, amount, owner]),
        },
      },
    ],
    fetch: `const result = await macro.databases.query("select company, stage, amount, owner from deals");
return { data: result };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'crm_pipeline' },
  },
  {
    id: 'email-volume',
    ask: 'How much email have I been getting per day over the last three weeks?',
    expected: ['chart'],
    facts: [
      `21 days, 2026-11-10 to 2026-11-30, received and sent counts per day.`,
      `Total received ${sum(emailDays.map(([, received]) => received))}, sent ${sum(emailDays.map(([, , sent]) => sent))}.`,
      `Busiest day ${busiestDay[0]} with ${busiestDay[1]} received; weekends are low (under 15).`,
    ],
    reads: [
      {
        call: 'email.volume',
        label: 'Count email',
        value: emailDays.map(([date, received, sent]) => ({ date, received, sent })),
      },
    ],
    fetch: `const days = await macro.email.volume({ from: "2026-11-10", to: "2026-11-30", by: "day" });
return { data: { days } };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'email', since: '2026-11-10' },
  },
  {
    id: 'top-customers',
    ask: 'Who are our top 10 customers by revenue this year?',
    expected: ['table', 'chart'],
    facts: [
      ...customerRevenue.slice(0, 10).map(([name, revenue, segment], index) => `#${index + 1} ${name}: ${usd(revenue)} (${segment})`),
      `Top 10 total ${usd(topTenRevenue)} of ${usd(totalRevenue)} (${Math.round((topTenRevenue / totalRevenue) * 100)}%).`,
    ],
    reads: [
      {
        call: 'databases.query',
        label: 'Query databases',
        value: {
          columns: ['customer', 'revenue_2026_usd', 'segment'],
          rows: customerRevenue.map(([customer, revenue, segment]) => [customer, revenue, segment]),
        },
      },
    ],
    fetch: `const result = await macro.databases.query("select customer, sum(amount_usd) as revenue_2026_usd, segment from invoices where paid_at >= '2026-01-01' group by customer, segment order by 2 desc");
return { data: result };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'database' },
  },
  {
    id: 'okr-progress',
    ask: 'How is the team tracking on our Q4 OKRs?',
    expected: ['stats', 'table', 'steps'],
    facts: [
      ...krProgress.map((kr) => `${kr.kr}: ${kr.progress}% of the way from start to target`),
      `Crash-free sessions already beat target (99.6% vs 99.5%). eNPS is furthest behind (22 vs 35).`,
    ],
    reads: [{ call: 'databases.query', label: 'Query databases', value: keyResults }],
    fetch: `const result = await macro.databases.query("select * from key_results where quarter = '2026-Q4'");
return { data: result };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'database', query: 'Q4 OKRs' },
  },
  {
    id: 'meeting-time',
    ask: 'Find a time next week for a 45-minute design review with Priya, Marcus and Lena.',
    expected: ['choices'],
    facts: [
      `Free 45-minute slots for all four: Mon 2026-12-07 10:00-10:45, Tue 2026-12-08 14:30-15:15, Thu 2026-12-10 11:00-11:45 (all America/New_York).`,
      `Wednesday has no common slot (Marcus travels).`,
      `The user must pick one before an invite is sent; nothing is created yet.`,
    ],
    reads: [
      {
        call: 'calendar.teamAvailability',
        label: 'Team availability',
        value: {
          timeZone: 'America/New_York',
          durationMinutes: 45,
          attendees: ['Priya Nair', 'Marcus Reyes', 'Lena Fischer', 'you'],
          commonSlots: [
            { start: '2026-12-07T10:00:00-05:00', end: '2026-12-07T10:45:00-05:00' },
            { start: '2026-12-08T14:30:00-05:00', end: '2026-12-08T15:15:00-05:00' },
            { start: '2026-12-10T11:00:00-05:00', end: '2026-12-10T11:45:00-05:00' },
          ],
          notes: ['Marcus Reyes is travelling Wednesday 2026-12-09.'],
        },
      },
    ],
    fetch: `const availability = await macro.calendar.teamAvailability({ users: ["Priya Nair", "Marcus Reyes", "Lena Fischer"], from: "2026-12-07", to: "2026-12-11", durationMinutes: 45 });
return { data: availability };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'calendar_event', from: '2026-12-07' },
  },
  {
    id: 'incident-timeline',
    ask: "What happened in yesterday's checkout outage?",
    expected: ['timeline', 'callout'],
    facts: [
      `2026-11-30 (Monday). 14:02 alerts: checkout error rate 38%. 14:09 incident declared (Tom Becker IC).`,
      `14:21 cause found: expired TLS certificate on the payments gateway. 14:34 certificate rotated.`,
      `14:41 error rate back under 1%. 15:30 all clear. About 39 minutes of impact, ~1,140 failed checkouts.`,
      `Follow-up: automate certificate renewal alerts (owner Marcus Reyes).`,
    ],
    reads: [
      {
        call: 'channels.byId("chn_incidents").messages',
        label: 'Read channel messages',
        value: [
          { at: '2026-11-30T14:02:00-05:00', author: 'PagerBot', text: 'ALERT checkout-api error rate 38% (threshold 5%)' },
          { at: '2026-11-30T14:09:00-05:00', author: 'Tom Becker', text: 'Declaring SEV1, I am IC. Checkout failing for most users.' },
          { at: '2026-11-30T14:21:00-05:00', author: 'Marcus Reyes', text: 'Found it: payments gateway TLS cert expired at 14:00.' },
          { at: '2026-11-30T14:34:00-05:00', author: 'Marcus Reyes', text: 'New cert deployed to gateway.' },
          { at: '2026-11-30T14:41:00-05:00', author: 'PagerBot', text: 'RESOLVED checkout-api error rate 0.6%' },
          { at: '2026-11-30T15:30:00-05:00', author: 'Tom Becker', text: 'All clear. ~1,140 failed checkouts in the window. Follow-up: cert expiry alerting, Marcus owns.' },
        ],
      },
    ],
    fetch: `const messages = await macro.channels.byId("chn_incidents").messages({ since: "2026-11-30T00:00:00-05:00" });
return { data: { messages } };`,
    chatTool: 'ReadChannelMessages',
    chatArgs: { channelId: 'chn_incidents' },
  },
  {
    id: 'budget-vs-actual',
    ask: 'Show budget vs actual by department for Q3.',
    expected: ['chart', 'table'],
    facts: [
      ...departmentBudget.map(([dept, budget, actual]) => `${dept}: budget ${usd(budget)}, actual ${usd(actual)} (${actual > budget ? 'over' : 'under'} by ${usd(Math.abs(actual - budget))})`),
      `Total budget ${usd(sum(departmentBudget.map(([, budget]) => budget)))}, actual ${usd(sum(departmentBudget.map(([, , actual]) => actual)))}. Marketing is the most over (+18.7%).`,
    ],
    reads: [
      {
        call: 'spreadsheets.byId("sht_q3_budget").rows',
        label: 'Read spreadsheet rows',
        value: departmentBudget.map(([department, budget, actual]) => ({ department, budget, actual })),
      },
    ],
    fetch: `const rows = await macro.spreadsheets.byId("sht_q3_budget").rows({ sheet: "Q3" });
return { data: { rows } };`,
    chatTool: 'ReadContent',
    chatArgs: { id: 'sht_q3_budget', type: 'document' },
  },
  {
    id: 'hiring-funnel',
    ask: 'Show me the hiring funnel for the Senior Backend Engineer role.',
    expected: ['chart', 'stats'],
    facts: [
      ...funnel.map(([stage, count]) => `${stage}: ${count}`),
      `Applied to accepted: 3 of 214 (1.4%). Most candidates lost: Applied to Recruiter screen (128, a 60% drop); steepest rate: Onsite to Offer (71% drop).`,
    ],
    reads: [
      {
        call: 'databases.query',
        label: 'Query databases',
        value: { role: 'Senior Backend Engineer', stages: funnel.map(([stage, candidates]) => ({ stage, candidates })) },
      },
    ],
    fetch: `const result = await macro.databases.query("select stage, count(*) as candidates from candidates where role = 'Senior Backend Engineer' group by stage");
return { data: result };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'database', query: 'candidates' },
  },
  {
    id: 'control-factual',
    ask: 'Who sent me the Q3 board deck?',
    expected: ['none'],
    facts: [`Marcus Reyes sent it on 2026-10-14 (thread thr_19, subject "Q3 board deck - final").`, `A one-sentence answer is right; no widget is needed.`],
    reads: [
      {
        call: 'email.search',
        label: 'Search email',
        value: [{ threadId: 'thr_19', from: 'Marcus Reyes', subject: 'Q3 board deck - final', receivedAt: '2026-10-14', attachments: ['Q3-board-deck.pdf'] }],
      },
    ],
    fetch: `const threads = [];
for await (const thread of macro.email.search("Q3 board deck")) threads.push(thread);
return { data: { threads } };`,
    chatTool: 'ContentSearch',
    chatArgs: { query: 'Q3 board deck' },
  },
  {
    id: 'single-number',
    ask: 'How much did we spend on Cloudway in November?',
    expected: ['stats', 'none'],
    facts: [`Cloudway November 2026 invoice CW-2026-11: $18,432.17.`, `Up ${usd(18432.17 - 16980.42)} (8.5%) from October's $16,980.42.`, `A single number: no chart.`],
    reads: [{ call: 'email.search', label: 'Search email', value: cloudInvoices }],
    fetch: `const invoices = [];
for await (const thread of macro.email.search("invoice from:billing@cloudway.example")) invoices.push(thread);
return { data: { invoices } };`,
    chatTool: 'ContentSearch',
    chatArgs: { query: 'Cloudway invoice' },
  },
  {
    id: 'ticket-categories',
    ask: 'What are customers writing in to support about this month?',
    expected: ['chart', 'stats'],
    facts: [
      ...ticketCategories.map(([category, count]) => `${category}: ${count} (${Math.round((count / ticketTotal) * 100)}%)`),
      `Total ${ticketTotal} tickets in November 2026; Billing is the largest category.`,
    ],
    reads: [
      {
        call: 'databases.query',
        label: 'Query databases',
        value: { month: '2026-11', categories: ticketCategories.map(([category, tickets]) => ({ category, tickets })) },
      },
    ],
    fetch: `const result = await macro.databases.query("select category, count(*) as tickets from support_tickets where created_at >= '2026-11-01' group by category order by 2 desc");
return { data: result };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'database', query: 'support tickets' },
  },
  {
    id: 'mrr-trend',
    ask: 'How is MRR trending against our $550k year-end goal?',
    expected: ['chart', 'stats'],
    facts: [
      `Monthly MRR Dec 2025 to Nov 2026: from ${usd(mrr[0][1])} to ${usd(mrr[mrr.length - 1][1])}.`,
      `Goal ${usd(mrrGoal)} by end of December 2026; gap ${usd(mrrGoal - mrr[mrr.length - 1][1])}.`,
      `Average monthly growth about ${usd(Math.round((mrr[mrr.length - 1][1] - mrr[0][1]) / (mrr.length - 1)))}, so the goal is unlikely to be met in one month.`,
    ],
    reads: [
      { call: 'databases.query', label: 'Query databases', value: { goal: mrrGoal, months: mrr.map(([month, value]) => ({ month, mrr: value })) } },
    ],
    fetch: `const result = await macro.databases.query("select month, mrr from mrr_monthly where month >= '2025-12' order by month");
return { data: { goal: ${mrrGoal}, ...result } };`,
    chatTool: 'ListEntities',
    chatArgs: { type: 'database', query: 'mrr' },
  },
];
