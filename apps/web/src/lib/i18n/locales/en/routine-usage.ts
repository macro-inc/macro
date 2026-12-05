/**
 * What a routine and its runs spent on AI: the Overview's chip, the Runs &
 * Usage tab's summary, a run's usage and the routines list's 30 days.
 */
export default {
  tab: 'Runs & Usage',
  back: 'Runs & Usage',
  /** A share of the plan's monthly AI allowance, e.g. "6.4% of allowance". */
  ofAllowance: '{{amount}} of allowance',
  tokens: '{{amount}} tokens',
  /** The Overview chip: the last 30 days. */
  overviewChip: '{{usage}} · 30d',
  overviewChipLabel:
    'AI usage in the last 30 days: {{usage}}. Open the usage summary',
  summary: 'Usage summary',
  summaryRuns: {
    one: '{{count}} run · {{acted}} acted · {{failed}} failed',
    other: '{{count}} runs · {{acted}} acted · {{failed}} failed',
  },
  windowsLabel: 'Usage window',
  windowCycle: 'This cycle',
  window7d: '7 days',
  window30d: '30 days',
  windowAll: 'All',
  /** The summary's window switch: short names. */
  window7dShort: '7d',
  window30dShort: '30d',
  rangeDetail:
    '{{range}} · every model call this routine’s runs made, plus the routines it created',
  rangeDetailShort: '{{range}} · includes routines it created',
  /** The read ran out and starts later than asked. */
  shortened: 'Since {{date}}: earlier usage is more than one read covers',
  summaryPartial:
    'At least this much: the routines it created are more than one read covers.',
  loading: 'Loading usage…',
  unavailable: 'Couldn’t load usage.',
  none: 'No AI usage in this window.',
  totalUsage: 'Total usage',
  ofMonthlyAllowance: 'of monthly allowance',
  tokensInOut: '{{tokensIn}} in · {{tokensOut}} out tokens',
  runs: 'Runs',
  actedFailed: '{{acted}} acted · {{failed}} failed',
  skippedCount: { one: '{{count}} skipped', other: '{{count}} skipped' },
  /**
   * The window's whole total, the routines it created included, over its
   * acted runs: not what one acted run spent on its own.
   */
  totalPerActedRun: 'Total per acted run',
  totalPerRun: '{{amount}} over all its runs',
  createdRoutines: 'Routines it created',
  countedInTotal: '{{amount}}, counted in the total',
  chartTitle: 'Daily usage and runs',
  chartLabel: 'Usage and runs by day',
  /** A long window's chart, whose bars are weeks. */
  chartTitleWeeks: {
    one: 'Weekly usage and runs',
    other: 'Usage and runs per {{count}} weeks',
  },
  chartLabelWeeks: {
    one: 'Usage and runs by week',
    other: 'Usage and runs by {{count}} weeks',
  },
  seriesAskAi: 'Ask AI',
  seriesCode: 'macro.ai in code',
  seriesCondition: 'Condition checks',
  seriesCreated: 'Created routines',
  seriesRuns: 'Runs',
  /** Under the chart's axis: the bars below it count runs. */
  chartRuns: 'runs',
  today: 'Today',
  dayDetail: {
    one: '{{date}}: {{usage}}, {{count}} run',
    other: '{{date}}: {{usage}}, {{count}} runs',
  },
  byStep: 'By step',
  shareOfRoutine: 'Share of this routine’s {{amount}}',
  columnStep: 'Step',
  columnRuns: 'Runs',
  columnAvgTokens: 'Avg tokens',
  columnUsage: 'Usage',
  columnShare: 'Share',
  stepNumbered: '{{index}} · {{title}}',
  stepUntitled: 'Step {{index}}',
  stepCode: 'Code',
  stepAskAi: 'Ask AI',
  stepCondition: 'Condition check',
  stepUpgrade: 'Code update for a new SDK',
  /** A rewrite of the routine's code for a new SDK: Macro's, never billed. */
  upgradeNotCounted: '{{tokens}} tokens, not counted',
  createdRow: {
    one: '{{count}} routine, rolled up below',
    other: '{{count}} routines, rolled up below',
  },
  stepRunsAvg: '{{runs}} runs · {{avg}} avg',
  byModel: 'By model',
  modelTokens: '{{tokensIn}} in · {{tokensOut}} out',
  modelCached: '{{tokens}} cached',
  webSearch: 'Web search',
  searches: { one: '{{count}} search', other: '{{count}} searches' },
  createdDeleted: 'Deleted routine',
  createdNoUsage: 'No AI usage',
  createdMore: { one: '{{count}} more', other: '{{count}} more' },
  heaviestRuns: 'Heaviest runs',
  runUsageLabel: 'AI usage of this run: {{usage}}',
  /** Beside a run's share, e.g. "0.28%". */
  runOfAllowance: 'of your monthly allowance',
  /** Beside a run's token count on plans without an allowance. */
  runTokensLabel: 'tokens',
  runTokens: '{{tokensIn}} tokens in · {{tokensOut}} out',
  runPartial:
    'At least this much: the run made more calls than one read covers.',
  runNone: 'This run used no AI.',
  codeCalls: {
    one: 'Code · {{count}} macro.ai call',
    other: 'Code · {{count}} macro.ai calls',
  },
  toolCalls: { one: '{{count}} tool call', other: '{{count}} tool calls' },
  followUp: 'Follow-up chat after the run',
  notCounted: '{{amount}}, not counted',
  createdNote:
    'Routines this run created bill to {{name}} when they run, not to this run.',
  listColumn: 'AI usage, 30 days',
  listUsage: '{{usage}} · 30d',
  atLeast: '≥{{amount}}',
};
