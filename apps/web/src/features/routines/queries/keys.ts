import { createQueryKeys } from '@lukemorales/query-key-factory';

export const scheduledActionKeys = createQueryKeys('scheduledAction', {
  all: null,
  list: null,
  /** Every active routine another routine's run created. */
  subRoutines: null,
  /** The caller's background drafts: drafting, ready and failed. */
  draftJobs: null,
  /** What one routine's runs created, finished one-time ones included. */
  children: (params: { scheduleId: string }) => ({
    queryKey: [params.scheduleId],
  }),
  catalog: (params: { timezone: string }) => ({
    queryKey: [params.timezone],
  }),
  detail: (params: { scheduleId: string }) => ({
    queryKey: [params.scheduleId],
  }),
  history: (params: { scheduleId: string }) => ({
    queryKey: [params.scheduleId, 'history'],
  }),
  codeUpgrades: (params: { scheduleId: string }) => ({
    queryKey: [params.scheduleId, 'code-upgrades'],
  }),
  /** Its knobs whose picked item its owner can't use now. */
  unusableItems: (params: { scheduleId: string }) => ({
    queryKey: [params.scheduleId, 'unusable-items'],
  }),
  template: (params: { scheduleId: string }) => ({
    queryKey: [params.scheduleId, 'template'],
  }),
  /** What one run spent on AI; read for its routine's owner. */
  runUsage: (params: { scheduleId: string; runId: string }) => ({
    queryKey: [params.scheduleId, 'run-usage', params.runId],
  }),
  /**
   * What a routine spent from `from` until now, by day in `timeZone`.
   * `from` is an instant, `all` (since its creation), or `cycle` while the
   * billing period "This cycle" starts at is unknown, which reads nothing.
   */
  usageSummary: (params: {
    scheduleId: string;
    from: string;
    timeZone: string;
  }) => ({
    queryKey: [params.scheduleId, 'usage', params.from, params.timeZone],
  }),
  /** What each of the owner's routines spent since `since`. */
  routinesUsage: (params: {
    routineIds: readonly string[];
    since: string;
  }) => ({
    queryKey: [params.since, ...params.routineIds],
  }),
  referenceAccess: (params: { itemId: string; itemType: string }) => ({
    queryKey: [params.itemId, params.itemType],
  }),
});
