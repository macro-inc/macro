import { fireAndForget } from '@core/util/fireAndForget';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
} from 'solid-js';
import {
  alreadyInMacro,
  alreadyInMacroSummary,
  buildPlanTree,
  canCopySkippedPage,
  crmTotals,
  driveTotals,
  EMPTY_IMPORT_DRAFT,
  type ImportDraft,
  type ImportPlanEntry,
  type ImportProgress,
  importCount,
  importReviewPhase,
  importVolume,
  initiallyCollapsed,
  isShared,
  planCounts,
  planningStatus,
  planSummary,
  planTotals,
  planTreeEntries,
  progressFromEntries,
  setExcluded,
  setShared,
  sharingSummary,
  visiblePlanNodes,
  withRowLists,
} from '../core/import-plan';
import type { Review, ReviewActions } from '../core/review';
import { createReviewController } from './review-controller';

export type ImportReviewSources = {
  review: Accessor<Review>;
  actions: ReviewActions;
  /** The plan rows this review presents. */
  entries: Accessor<ImportPlanEntry[]>;
  /** The run's latest report; `undefined` until it has loaded. */
  report: Accessor<ImportProgress | undefined>;
  canAct: Accessor<boolean>;
  /** Stops the run; resolves `false` when the request failed. */
  stop: () => Promise<boolean>;
};

/**
 * One import review: the plan the owner trims and approves, then the run's
 * progress. Edits go through the review controller, which serializes saves.
 */
export function createImportReview(sources: ImportReviewSources) {
  const controller = createReviewController(sources.review, sources.actions);
  const record = controller.record;
  const item = () => {
    const review = record();
    return review.kind === 'import' ? review.items[0] : undefined;
  };
  // Shown until the review is reloaded; the controller saves it in order.
  const [editedDraft, setEditedDraft] = createSignal<ImportDraft>();
  const [dependencyScope, setDependencyScope] = createSignal<
    ReadonlySet<string>
  >(new Set());
  const [refreshingDependencies, setRefreshingDependencies] =
    createSignal(false);
  const draft = (): ImportDraft => {
    const saved = item();
    const current =
      editedDraft() ?? (saved ? withRowLists(saved.draft) : EMPTY_IMPORT_DRAFT);
    const excluded = new Set(current.excluded);
    for (const entry of sources.entries()) {
      if (entry.linkedFrom?.length && !dependencyScope().has(entry.id))
        excluded.add(entry.id);
    }
    return { ...current, excluded: [...excluded] };
  };
  const entriesById = createMemo(
    () => new Map(sources.entries().map((entry) => [entry.id, entry]))
  );
  const copyOverrides = createMemo(() => new Set(draft().copySkipped));
  function isCopyOverride(id: string): boolean {
    const entry = entriesById().get(id);
    return Boolean(
      entry &&
        copyOverrides().has(id) &&
        canCopySkippedPage(entry, draft().source)
    );
  }
  const effectiveEntries = createMemo(() =>
    sources
      .entries()
      .map((entry) =>
        isCopyOverride(entry.id)
          ? { ...entry, decision: 'copy' as const, reason: null }
          : entry
      )
  );
  const nodes = createMemo(() =>
    buildPlanTree(planTreeEntries(sources.entries()))
  );
  const [collapsed, setCollapsed] = createSignal<ReadonlySet<string>>();
  // Databases whose sample rows are showing; kept here so a refreshed plan
  // keeps them open.
  const [showingRows, setShowingRows] = createSignal<ReadonlySet<string>>(
    new Set()
  );
  const collapsedIds = () => collapsed() ?? initiallyCollapsed(nodes());
  const [stopping, setStopping] = createSignal(false);
  const [stopFailed, setStopFailed] = createSignal(false);

  const progress = (): ImportProgress | undefined => {
    const report = sources.report();
    if (!report) return undefined;
    if (report.reviewId === record().id) return report;
    // A newer run replaced this one; its rows still say how it ended.
    if (item()?.status === 'completed')
      return progressFromEntries(record().id, sources.entries());
    // Planning again clears the run's review, so a plan that failed names
    // none: this review's plan can no longer be approved. That failure may
    // come from a later plan than the one this card showed; its reason is
    // still why nothing here can be imported.
    if (
      item()?.status === 'pending' &&
      report.status === 'failed' &&
      report.reviewId === null
    )
      return report;
    return undefined;
  };
  const phase = () => importReviewPhase(record(), item(), progress());
  const locked = () =>
    !sources.canAct() ||
    controller.busy() ||
    refreshingDependencies() ||
    Boolean(controller.error()) ||
    controller.stale() ||
    record().presentedAt == null;
  const editable = () => !locked() && phase().kind === 'plan';
  // A plan that failed can still be dismissed, so the review settles.
  const dismissable = () =>
    !locked() && (phase().kind === 'plan' || phase().kind === 'planFailed');
  const count = () => importCount(effectiveEntries(), draft().excluded);
  const volume = () => importVolume(effectiveEntries(), draft().excluded);

  let refreshedDependencies = '';
  createEffect(() => {
    const ids = sources
      .entries()
      .filter((entry) => entry.linkedFrom?.length)
      .map((entry) => entry.id)
      .sort();
    const key = ids.join(',');
    if (
      key === refreshedDependencies ||
      controller.busy() ||
      controller.saving() ||
      controller.error() ||
      record().presentedAt == null
    )
      return;
    refreshedDependencies = key;
    // New dependencies can arrive after presentation. Keep them as links
    // until the server has saved the exclusions and acknowledged their scope.
    setRefreshingDependencies(true);
    fireAndForget(
      (async () => {
        try {
          if ((await controller.flush()) && (await controller.reload())) {
            setEditedDraft(undefined);
            setDependencyScope(new Set(ids));
          }
        } finally {
          setRefreshingDependencies(false);
        }
      })(),
      'agent-reviews'
    );
  });

  function setIncluded(id: string, included: boolean) {
    const current = item();
    if (!current || !editable()) return;
    const entry = entriesById().get(id);
    const saved = draft();
    let next: ImportDraft;
    if (entry && canCopySkippedPage(entry, saved.source)) {
      const copySkipped = new Set(saved.copySkipped);
      if (included) copySkipped.add(id);
      else copySkipped.delete(id);
      next = {
        ...saved,
        copySkipped: [...copySkipped],
        excluded: saved.excluded.filter((excluded) => excluded !== id),
      };
    } else {
      next = setExcluded(
        saved,
        nodes().map((node) =>
          isCopyOverride(node.id) ? { ...node, decision: 'copy' } : node
        ),
        id,
        !included
      );
    }
    setEditedDraft(next);
    controller.edit(current.id, { kind: 'import', draft: next });
  }
  function setSharedWithTeam(id: string, shared: boolean) {
    const current = item();
    if (!current || !editable()) return;
    const next = setShared(draft(), nodes(), id, shared);
    setEditedDraft(next);
    controller.edit(current.id, { kind: 'import', draft: next });
  }
  function toggleRows(id: string) {
    const next = new Set(showingRows());
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setShowingRows(next);
  }
  function toggleExpanded(id: string) {
    const next = new Set(collapsedIds());
    if (next.has(id)) next.delete(id);
    else next.add(id);
    setCollapsed(next);
  }
  async function approve(): Promise<boolean> {
    if (!editable() || count() === 0) return false;
    return controller.decide('submit', []);
  }
  async function dismiss(): Promise<boolean> {
    if (!dismissable()) return false;
    return controller.decide('dismiss', []);
  }
  async function stop(): Promise<boolean> {
    if (!sources.canAct() || stopping()) return false;
    setStopping(true);
    setStopFailed(false);
    try {
      const stopped = await sources.stop();
      setStopFailed(!stopped);
      return stopped;
    } finally {
      setStopping(false);
    }
  }
  async function reload(): Promise<boolean> {
    const reloaded = await controller.reload();
    if (reloaded) {
      setEditedDraft(undefined);
      setDependencyScope(
        new Set(
          sources
            .entries()
            .filter((entry) => entry.linkedFrom?.length)
            .map((entry) => entry.id)
        )
      );
    }
    return reloaded;
  }

  return {
    title: () => record().title,
    phase,
    progress,
    summary: () =>
      planSummary(
        phase().kind === 'plan' && copyOverrides().size
          ? planCounts(effectiveEntries())
          : (progress()?.counts ?? planCounts(sources.entries())),
        volume(),
        draft().source
      ),
    sharingSummary: () =>
      sharingSummary(
        effectiveEntries(),
        draft(),
        sources.report()?.onTeam ?? true
      ),
    totals: () => [
      ...planTotals(effectiveEntries(), draft().excluded, draft().source),
      // A newer run's owners and losses are not this review's.
      ...crmTotals(
        sources.report()?.reviewId === record().id
          ? sources.report()?.crm
          : undefined,
        draft().source
      ),
      ...driveTotals(
        sources.report()?.reviewId === record().id
          ? sources.report()?.drive
          : undefined
      ),
    ],
    planningStatus: () =>
      planningStatus(progress(), sources.entries(), draft().source),
    alreadyInMacroSummary: () => alreadyInMacroSummary(sources.entries()),
    alreadyInMacro: () => alreadyInMacro(sources.entries()),
    nodes: () => visiblePlanNodes(nodes(), collapsedIds()),
    hasPlan: () => nodes().length > 0,
    isCollapsed: (id: string) => collapsedIds().has(id),
    isShowingRows: (id: string) => showingRows().has(id),
    isExcluded: (id: string) => draft().excluded.includes(id),
    isCopyOverride,
    isShared: (id: string) => {
      const entry = entriesById().get(id);
      return entry ? isShared(entry, draft()) : false;
    },
    count,
    volume,
    editable,
    dismissable,
    working: controller.busy,
    stopping,
    stopFailed,
    error: controller.error,
    validation: controller.validation,
    stale: controller.stale,
    setIncluded,
    setShared: setSharedWithTeam,
    toggleExpanded,
    toggleRows,
    approve,
    dismiss,
    stop,
    reload,
  };
}
