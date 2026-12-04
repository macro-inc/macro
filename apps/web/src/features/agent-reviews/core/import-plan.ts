import type { NotionImportReport } from '@queries/import';
import type { ImportDraft as SavedImportDraft } from '@service-agent-reviews/generated/types';
import type { CrmLoss } from '@service-cognition/generated/schemas';
import type { DriveLoss } from '@service-cognition/generated/schemas/driveLoss';
import type { RunErrorKind } from '@service-cognition/import';
import { match } from 'ts-pattern';
import type { Review, ReviewItem } from './review';

/** What a workspace import does with one Notion object. */
export type ImportPlanDecision = 'copy' | 'tasks' | 'skip' | 'hand';

/** Which Notion columns become a task list's task fields. */
export type ImportTaskFields = {
  status: string | null;
  priority: string | null;
  due: string | null;
  assignee: string | null;
};

/** One Notion object in an import plan. */
export type ImportPlanEntry = {
  /** Titles of planned objects requiring this linked source. */
  linkedFrom?: string[];
  /** Titles of planned objects displaying this source inline. */
  inlineOn?: string[];
  id: string;
  parentId: string | null;
  kind:
    | 'page'
    | 'database'
    | 'task'
    | 'project'
    | 'pipeline'
    | 'company'
    | 'contact'
    | 'deal'
    | 'folder'
    | 'file';
  title: string;
  /** `null` while planning has not decided it yet. */
  decision: ImportPlanDecision | null;
  reason: string | null;
  rows: number | null;
  /** A few of a database's row titles. */
  sampleTitles: string[];
  /** For a task list: the columns its task fields come from. */
  taskFields: ImportTaskFields | null;
  status: 'staged' | 'importing' | 'imported' | 'discarded';
  error: string | null;
  /** The plan shares the written object with the owner's team. */
  shared: boolean;
  /** Why it is shared or kept private. */
  sharedReason: string | null;
  /** The owner may change `shared`. */
  shareable: boolean;
  /** A teammate's copy, already shared with the team, that this row links to. */
  alreadyImported: ImportedCopy | null;
};

/** A teammate's import of the same Notion object. */
export type ImportedCopy = {
  /** The teammate's email. */
  by: string;
  entityId: string;
  /** A Macro entity type, e.g. `md`, `project`, or `database`. */
  entityType: string;
};

/** A plan entry placed in its tree, in depth-first order. */
export type ImportPlanNode = ImportPlanEntry & {
  depth: number;
  childIds: string[];
};

export type ImportPlanCounts = {
  pages: number;
  databases: number;
  copy: number;
  tasks: number;
  skip: number;
  hand: number;
  /** Not decided yet. */
  deciding: number;
};

export type ImportReportItem = { id: string; title: string; reason: string };

export type ReviewOmission = NonNullable<
  NotionImportReport['details']
>['notImported'][number];

/** Count review skips by default, using samples only for older reports. */
export function omissionTotals(
  details: NotionImportReport['details'],
  kind?: ReviewOmission['kind']
) {
  const includes = (choice: ReviewOmission['kind']) =>
    kind ? choice === kind : choice !== 'by_hand';
  const totals = { pages: 0, databases: 0, other: 0, total: 0 };
  if (details?.omissionCounts) {
    for (const count of details.omissionCounts) {
      if (!includes(count.kind)) continue;
      totals.pages += count.pages;
      totals.databases += count.databases;
      totals.other += count.other;
    }
  } else {
    for (const omission of details?.notImported ?? []) {
      if (!includes(omission.kind)) continue;
      if (omission.item.kind === 'page') totals.pages += 1;
      else if (omission.item.kind === 'data_source') totals.databases += 1;
      else totals.other += 1;
    }
  }
  totals.total = totals.pages + totals.databases + totals.other;
  return totals;
}

/** Use the same noun for a choice's total and sample size. */
export function omissionNoun(totals: ReturnType<typeof omissionTotals>) {
  if (totals.total === totals.pages) return 'page';
  if (totals.total === totals.databases) return 'database';
  return 'item';
}

export function omissionCountLabel(
  totals: ReturnType<typeof omissionTotals>
): string {
  const noun = omissionNoun(totals);
  return plural(totals.total, noun, noun + 's');
}

/** Where the import run stands, as the server reports it. */
export type ImportProgress = {
  warnings?: string[];
  details?: NotionImportReport['details'];
  confirmed?: NotionImportReport['confirmed'];
  reviewId: string | null;
  status:
    | 'running'
    | 'ready'
    | 'importing'
    | 'completed'
    | 'failed'
    | 'dismissed'
    | null;
  /** Why the run failed, when it did and the server recorded the kind. */
  errorKind: RunErrorKind | null;
  /** The run's report text, written by Macro (never a provider's text). */
  error: string | null;
  /** What planning has found in Notion so far, while it reads it. */
  scanned: { pages: number; databases: number } | null;
  /** Without a team, everything stays with the owner. */
  onTeam: boolean;
  counts: ImportPlanCounts;
  imported: number;
  waiting: number;
  writing: number;
  failures: ImportReportItem[];
  failureCount?: number;
  /** A CRM plan's owners and what it cannot carry over (HubSpot, Attio). */
  crm: CrmPlanReport | null;
  /** What a Google Drive plan leaves in Drive. */
  drive: DrivePlanReport | null;
};

/** A CRM plan's owner matching and losses. */
export type CrmPlanReport = {
  owners: number;
  ownersMatched: number;
  /** Records the write created, and records it matched to ones already there. */
  created: number;
  linked: number;
  losses: { loss: CrmLoss; count: number }[];
};

/** A Google Drive plan's items left behind. */
export type DrivePlanReport = {
  /** Items the account sees outside My Drive, which are not imported. */
  outsideMyDrive: number;
  /** The largest file the import downloads, in bytes. */
  fileLimit: number;
  /** Bytes of the uploaded files to download, as Drive lists them. */
  bytes: number;
  /** Sheets and Slides, whose size is known only once exported. */
  exports: number;
  /** Items of this Drive still in Macro from an earlier import. */
  alreadyImported: number;
  losses: { loss: DriveLoss; count: number }[];
};

export type ImportReviewPhase =
  | { kind: 'preparing' }
  | { kind: 'planning' }
  | { kind: 'plan' }
  /** Planning failed before the plan was approved; nothing can be approved. */
  | { kind: 'planFailed'; errorKind: RunErrorKind | null }
  | { kind: 'starting' }
  | { kind: 'importing' }
  | { kind: 'completed' }
  | { kind: 'stopped' }
  /** An approved import's write failed; `errorKind` says why. */
  | { kind: 'failed'; errorKind: RunErrorKind | null }
  /** `planFailure` when the plan had failed before it was dismissed. */
  | {
      kind: 'dismissed';
      planFailure: { errorKind: RunErrorKind | null } | null;
    }
  | { kind: 'unknown'; error: string | null };

/**
 * The saved draft of an import review. `shared` and `personal` hold the rows
 * the owner switched to or from team sharing, against the plan's choice.
 */
export type ImportDraft = Omit<Required<SavedImportDraft>, 'copySkipped'> &
  Pick<SavedImportDraft, 'copySkipped'>;

/** A saved import draft with its omitted row lists filled in. */
export function withRowLists(draft: SavedImportDraft): ImportDraft {
  return {
    source: draft.source,
    excluded: draft.excluded ?? [],
    shared: draft.shared ?? [],
    personal: draft.personal ?? [],
    ...(draft.copySkipped?.length ? { copySkipped: draft.copySkipped } : {}),
  };
}

export const EMPTY_IMPORT_DRAFT: ImportDraft = {
  source: 'notion',
  excluded: [],
  shared: [],
  personal: [],
};

/** Whether a decision writes anything, and so can be left out. */
export function isWritten(decision: ImportPlanDecision | null): boolean {
  return match(decision)
    .with('copy', 'tasks', () => true)
    .with('skip', 'hand', null, () => false)
    .exhaustive();
}

/** The review can promote a skipped Notion page to a copy. */
export function canCopySkippedPage(
  entry: ImportPlanEntry,
  source: ImportDraft['source']
): boolean {
  return (
    source === 'notion' &&
    entry.kind === 'page' &&
    entry.status === 'staged' &&
    entry.decision === 'skip' &&
    entry.alreadyImported === null
  );
}

/** Whether an entry becomes a new Macro object when the plan is approved. */
function isNew(entry: ImportPlanEntry): boolean {
  return isWritten(entry.decision) && entry.alreadyImported === null;
}

/**
 * The entries the plan tree shows: everything not already in Macro. A child
 * of an already-imported entry moves up to its nearest ancestor still shown.
 */
export function planTreeEntries(entries: ImportPlanEntry[]): ImportPlanEntry[] {
  const byId = new Map(entries.map((entry) => [entry.id, entry]));
  const shownParent = (parentId: string | null): string | null => {
    const seen = new Set<string>();
    let current = parentId;
    while (current !== null && !seen.has(current)) {
      seen.add(current);
      const parent = byId.get(current);
      if (!parent || parent.alreadyImported === null) return current;
      current = parent.parentId;
    }
    return null;
  };
  return entries
    .filter((entry) => entry.alreadyImported === null)
    .map((entry) => ({ ...entry, parentId: shownParent(entry.parentId) }));
}

/**
 * Entries a teammate already imported and shared with the team. One whose
 * own write then failed (its link to the copy was refused) is this review's
 * failure, as the import report counts it, not a copy.
 */
export function alreadyInMacro(
  entries: ImportPlanEntry[]
): (ImportPlanEntry & { alreadyImported: ImportedCopy })[] {
  return entries.flatMap((entry) =>
    entry.alreadyImported && !isFailed(entry)
      ? [{ ...entry, alreadyImported: entry.alreadyImported }]
      : []
  );
}

/** Whether the entry's write failed and left it staged for a new plan. */
function isFailed(entry: ImportPlanEntry): boolean {
  return entry.status === 'staged' && entry.error !== null;
}

/**
 * Orders entries depth-first under their parents. An entry whose parent is
 * not in the plan is a root; a cycle is broken where it is first revisited.
 */
export function buildPlanTree(entries: ImportPlanEntry[]): ImportPlanNode[] {
  const ids = new Set(entries.map((entry) => entry.id));
  const children = new Map<string, ImportPlanEntry[]>();
  const roots: ImportPlanEntry[] = [];
  for (const entry of entries) {
    if (
      entry.parentId &&
      entry.parentId !== entry.id &&
      ids.has(entry.parentId)
    ) {
      const siblings = children.get(entry.parentId) ?? [];
      siblings.push(entry);
      children.set(entry.parentId, siblings);
    } else {
      roots.push(entry);
    }
  }
  const placed = new Set<string>();
  const nodes: ImportPlanNode[] = [];
  const place = (entry: ImportPlanEntry, depth: number) => {
    if (placed.has(entry.id)) return;
    placed.add(entry.id);
    const below = (children.get(entry.id) ?? []).filter(
      (child) => !placed.has(child.id)
    );
    nodes.push({ ...entry, depth, childIds: below.map((child) => child.id) });
    for (const child of below) place(child, depth + 1);
  };
  for (const root of roots) place(root, 0);
  // Entries only reachable through a cycle become roots.
  for (const entry of entries) place(entry, 0);
  return nodes;
}

/** The nodes left showing when the given nodes are collapsed. */
export function visiblePlanNodes(
  nodes: ImportPlanNode[],
  collapsed: ReadonlySet<string>
): ImportPlanNode[] {
  const visible: ImportPlanNode[] = [];
  let hiddenBelow: number | null = null;
  for (const node of nodes) {
    if (hiddenBelow !== null && node.depth > hiddenBelow) continue;
    hiddenBelow = null;
    visible.push(node);
    if (collapsed.has(node.id) && node.childIds.length > 0)
      hiddenBelow = node.depth;
  }
  return visible;
}

/** Nodes with children below the top level start collapsed. */
export function initiallyCollapsed(nodes: ImportPlanNode[]): Set<string> {
  // A failed object is never hidden under a collapsed parent.
  const byId = new Map(nodes.map((node) => [node.id, node]));
  const aboveFailures = new Set<string>();
  for (const node of nodes) {
    if (!node.error) continue;
    let parent = node.parentId;
    while (parent !== null && !aboveFailures.has(parent)) {
      aboveFailures.add(parent);
      parent = byId.get(parent)?.parentId ?? null;
    }
  }
  return new Set(
    nodes
      .filter(
        (node) =>
          node.depth > 0 &&
          node.childIds.length > 0 &&
          !aboveFailures.has(node.id)
      )
      .map((node) => node.id)
  );
}

/** The node and everything below it. */
function subtree(nodes: ImportPlanNode[], id: string): string[] {
  const byId = new Map(nodes.map((node) => [node.id, node]));
  const out: string[] = [];
  const visit = (current: string) => {
    const node = byId.get(current);
    if (!node || out.includes(current)) return;
    out.push(current);
    for (const child of node.childIds) visit(child);
  };
  visit(id);
  return out;
}

/**
 * Leaves an object (and the written objects below it) out of the import, or
 * brings them back. Objects that are never written are not recorded.
 */
export function setExcluded(
  draft: ImportDraft,
  nodes: ImportPlanNode[],
  id: string,
  excluded: boolean
): ImportDraft {
  const written = new Set(
    nodes.filter((node) => isWritten(node.decision)).map((node) => node.id)
  );
  const dependencies = new Set(
    nodes.filter((node) => node.linkedFrom?.length).map((node) => node.id)
  );
  const affected = subtree(nodes, id).filter(
    (entry) =>
      written.has(entry) &&
      (excluded || entry === id || !dependencies.has(entry))
  );
  const next = draft.excluded.filter((entry) => !affected.includes(entry));
  return {
    ...draft,
    excluded: excluded ? [...next, ...affected] : next,
  };
}

/** Whether the object is shared with the team when it is written. */
export function isShared(entry: ImportPlanEntry, draft: ImportDraft): boolean {
  if (!entry.shareable) return entry.shared;
  if (draft.shared.includes(entry.id)) return true;
  if (draft.personal.includes(entry.id)) return false;
  return entry.shared;
}

/**
 * Shares an object (and the shareable written objects below it) with the
 * team, or keeps them to the owner. Only choices that differ from the plan
 * are recorded.
 */
export function setShared(
  draft: ImportDraft,
  nodes: ImportPlanNode[],
  id: string,
  shared: boolean
): ImportDraft {
  const changeable = new Map(
    nodes
      .filter((node) => node.shareable && isNew(node))
      .map((node) => [node.id, node])
  );
  const affected = subtree(nodes, id).flatMap((entry) => {
    const node = changeable.get(entry);
    return node ? [node] : [];
  });
  const ids = new Set(affected.map((node) => node.id));
  const overrides = affected.filter((node) => node.shared !== shared);
  const added = overrides.map((node) => node.id);
  const sharedIds = draft.shared.filter((entry) => !ids.has(entry));
  const personalIds = draft.personal.filter((entry) => !ids.has(entry));
  return {
    ...draft,
    shared: shared ? [...sharedIds, ...added] : sharedIds,
    personal: shared ? personalIds : [...personalIds, ...added],
  };
}

/**
 * e.g. "12 shared with your team · 3 only you", over the objects approving
 * the plan writes; empty when it writes nothing. Without a team, says why
 * everything stays with the owner.
 */
export function sharingSummary(
  entries: ImportPlanEntry[],
  draft: ImportDraft,
  onTeam: boolean
): string {
  let team = 0;
  let personal = 0;
  for (const entry of entries) {
    if (!isNew(entry) || draft.excluded.includes(entry.id)) continue;
    if (isShared(entry, draft)) team += 1;
    else personal += 1;
  }
  if (!onTeam) {
    return personal > 0
      ? `${personal} only you — you're not on a team, so nothing is shared`
      : '';
  }
  return [
    team > 0 ? `${team} shared with your team` : '',
    personal > 0 ? `${personal} only you` : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/** e.g. "4 already in Macro (imported by ana@acme.com, bo@acme.com)". */
export function alreadyInMacroSummary(entries: ImportPlanEntry[]): string {
  const copies = alreadyInMacro(entries);
  if (copies.length === 0) return '';
  const by = [...new Set(copies.map((entry) => entry.alreadyImported.by))];
  return `${copies.length} already in Macro (imported by ${by.join(', ')})`;
}

/** Objects the import will write once approved. */
export function importCount(
  entries: ImportPlanEntry[],
  excluded: readonly string[]
): number {
  return entries.filter((entry) => isNew(entry) && !excluded.includes(entry.id))
    .length;
}

/** What approving the plan writes, in real numbers: every row is counted. */
export type ImportVolume = {
  projects: number;
  /** CRM deal pipelines, companies, contacts and deals. */
  pipelines: number;
  companies: number;
  contacts: number;
  deals: number;
  /** Google Drive folders and files (Docs count as documents). */
  folders: number;
  files: number;
  documents: number;
  databases: number;
  rows: number;
  taskLists: number;
  tasks: number;
};

/** The volume the plan writes, leaving out `excluded` entries. */
export function importVolume(
  entries: ImportPlanEntry[],
  excluded: readonly string[]
): ImportVolume {
  const volume: ImportVolume = {
    projects: 0,
    pipelines: 0,
    companies: 0,
    contacts: 0,
    deals: 0,
    folders: 0,
    files: 0,
    documents: 0,
    databases: 0,
    rows: 0,
    taskLists: 0,
    tasks: 0,
  };
  for (const entry of entries) {
    if (excluded.includes(entry.id) || entry.alreadyImported) continue;
    match(entry.decision)
      .with('copy', () => {
        if (entry.kind === 'database') {
          volume.databases += 1;
          volume.rows += entry.rows ?? 0;
        } else if (entry.kind === 'task') {
          volume.tasks += 1;
        } else if (entry.kind === 'project') {
          volume.projects += 1;
        } else if (entry.kind === 'pipeline') {
          volume.pipelines += 1;
        } else if (entry.kind === 'company') {
          volume.companies += 1;
        } else if (entry.kind === 'contact') {
          volume.contacts += 1;
        } else if (entry.kind === 'deal') {
          volume.deals += 1;
        } else if (entry.kind === 'folder') {
          volume.folders += 1;
        } else if (entry.kind === 'file') {
          volume.files += 1;
        } else {
          volume.documents += 1;
        }
      })
      .with('tasks', () => {
        volume.taskLists += 1;
        volume.tasks += entry.rows ?? 0;
      })
      .with('skip', 'hand', null, () => {})
      .exhaustive();
  }
  return volume;
}

/** One line of the plan's totals, e.g. "Databases 18 (405 rows)". */
export type ImportTotal = { label: string; value: string };

/** What the plan holds per kind, leaving out empty kinds. */
export function planTotals(
  entries: ImportPlanEntry[],
  excluded: readonly string[],
  source: ImportDraft['source'] = 'notion'
): ImportTotal[] {
  const volume = importVolume(entries, excluded);
  const skipped = entries.filter(
    (entry) => entry.decision === 'skip' && entry.alreadyImported === null
  ).length;
  const already = alreadyInMacro(entries).length;
  return [
    volume.projects > 0
      ? { label: 'Projects', value: `${volume.projects}` }
      : null,
    volume.pipelines > 0
      ? { label: 'Pipelines', value: `${volume.pipelines}` }
      : null,
    volume.companies > 0
      ? { label: 'Companies', value: `${volume.companies}` }
      : null,
    volume.contacts > 0
      ? {
          label: source === 'attio' ? 'People' : 'Contacts',
          value: `${volume.contacts}`,
        }
      : null,
    volume.deals > 0 ? { label: 'Deals', value: `${volume.deals}` } : null,
    volume.folders > 0
      ? { label: 'Folders', value: `${volume.folders}` }
      : null,
    volume.files > 0 ? { label: 'Files', value: `${volume.files}` } : null,
    volume.tasks > 0 && volume.taskLists === 0
      ? { label: 'Tasks', value: `${volume.tasks}` }
      : null,
    volume.documents > 0
      ? { label: 'Documents', value: `${volume.documents}` }
      : null,
    volume.databases > 0
      ? {
          label: 'Databases',
          value: `${volume.databases} (${plural(volume.rows, 'row', 'rows')})`,
        }
      : null,
    volume.taskLists > 0
      ? {
          label: 'Task lists',
          value: `${volume.taskLists} (${plural(volume.tasks, 'task', 'tasks')})`,
        }
      : null,
    skipped > 0 ? { label: 'Skipped', value: `${skipped}` } : null,
    already > 0 ? { label: 'Already in Macro', value: `${already}` } : null,
  ].filter((total): total is ImportTotal => total !== null);
}

/** How each CRM loss reads in the plan's totals; Attio's contacts are people. */
function crmLossLabel(loss: CrmLoss, source: ImportDraft['source']): string {
  const contacts = source === 'attio' ? 'People' : 'Contacts';
  return (
    match(loss)
      // Attio counts deals (one per deal, an owner may hold many) whose owner
      // is no team member or no workspace member at all.
      .with('owner_not_member', () =>
        source === 'attio'
          ? 'Deals with an unmapped owner'
          : 'Owners not on your team'
      )
      .with('deal_without_company', () => 'Deals without a company')
      .with('deal_without_pipeline', () => 'Deals in archived pipelines')
      .with('extra_company_links', () => 'Extra company links')
      .with('domain_rejected', () => 'Companies without a usable domain')
      .with('unsupported_currency', () => 'Unsupported currencies')
      .with('additional_domains', () => 'Extra company domains')
      .with('company_owner', () => 'Company owners')
      .with('merged_company', () => 'Companies merged by domain')
      .with('merged_contact', () => `${contacts} merged by email`)
      .with(
        'contact_without_company',
        () => `${contacts} without their company`
      )
      // A pipeline entry tracks a deal's company, not its people.
      .with('deal_people', () => 'People linked to deals')
      .with('archived_stage', () => 'Deals in archived stages')
      .exhaustive()
  );
}

/** A CRM plan's owner matching and what it leaves behind. */
export function crmTotals(
  report: CrmPlanReport | null | undefined,
  source: ImportDraft['source']
): ImportTotal[] {
  if (!report) return [];
  return [
    ...(report.owners > 0
      ? [
          {
            // Attio's owners are workspace members; other owners are counted
            // as deals with an unmapped owner.
            label:
              source === 'attio'
                ? 'Workspace-member owners matched'
                : 'Owners matched',
            value: `${report.ownersMatched} of ${report.owners}`,
          },
        ]
      : []),
    ...(report.created > 0
      ? [{ label: 'Created', value: `${report.created}` }]
      : []),
    ...(report.linked > 0
      ? [{ label: 'Matched existing', value: `${report.linked}` }]
      : []),
    ...report.losses.map((loss) => ({
      label: crmLossLabel(loss.loss, source),
      value: `${loss.count}`,
    })),
  ];
}

/** How each Google Drive loss reads in the plan's totals. */
function driveLossLabel(loss: DriveLoss, fileLimit: number): string {
  return match(loss)
    .with(
      'too_large',
      () => `Files over ${Math.round(fileLimit / (1024 * 1024))} MB`
    )
    .with('unknown_size', () => 'Files Drive lists without a size')
    .with('restricted', () => "Files their owners don't allow downloading")
    .with('unsupported_file_type', () => 'File types Macro cannot store')
    .with('unsupported_google_type', () => 'Forms and other Google types')
    .with('shortcut', () => 'Shortcuts')
    .exhaustive();
}

/** Uploaded files' total size, and the exports sized only once made. */
function downloadSize(report: DrivePlanReport): string {
  const megabytes = report.bytes / (1024 * 1024);
  const size =
    report.bytes === 0
      ? ''
      : megabytes < 1
        ? 'under 1 MB'
        : `${Math.round(megabytes)} MB`;
  if (report.exports === 0) return size;
  const exports = plural(
    report.exports,
    'Sheet or Slides deck',
    'Sheets and Slides decks'
  );
  return size ? `${size} plus ${exports}` : exports;
}

/** What a Google Drive plan leaves in Drive. */
export function driveTotals(
  report: DrivePlanReport | null | undefined
): ImportTotal[] {
  if (!report) return [];
  return [
    ...(report.bytes > 0 || report.exports > 0
      ? [{ label: 'To download', value: downloadSize(report) }]
      : []),
    ...report.losses.map((loss) => ({
      label: driveLossLabel(loss.loss, report.fileLimit),
      value: `${loss.count}`,
    })),
    ...(report.outsideMyDrive > 0
      ? [{ label: 'Outside My Drive', value: `${report.outsideMyDrive}` }]
      : []),
    ...(report.alreadyImported > 0
      ? [{ label: 'Already in Macro', value: `${report.alreadyImported}` }]
      : []),
  ];
}

/**
 * What planning is doing: reading Notion until the plan is staged, then
 * deciding each object, e.g. "Deciding what to import: 40 of 84 decided".
 */
export function planningStatus(
  progress: ImportProgress | undefined,
  entries: ImportPlanEntry[],
  source: ImportDraft['source'] = 'notion'
): string {
  if (entries.length === 0) {
    const scanned = progress?.scanned;
    return scanned
      ? `Reading ${sourceLabel(source)}: ${plural(scanned.pages, ...scanUnits(source).items)}, ${plural(scanned.databases, ...scanUnits(source).groups)}`
      : `Reading ${sourceLabel(source)}…`;
  }
  const decided = entries.filter((entry) => entry.decision !== null).length;
  return `Deciding what to import: ${decided} of ${entries.length} decided`;
}

/** e.g. "54 pages, 18 databases (405 rows), 33 tasks". */
export function volumeLabel(
  volume: ImportVolume,
  source: ImportDraft['source'] = 'notion'
): string {
  const parts = [
    volume.documents > 0 ? plural(volume.documents, 'page', 'pages') : '',
    volume.databases > 0
      ? `${plural(volume.databases, 'database', 'databases')} (${plural(volume.rows, 'row', 'rows')})`
      : '',
    volume.tasks > 0 ? plural(volume.tasks, 'task', 'tasks') : '',
    volume.projects > 0 ? plural(volume.projects, 'project', 'projects') : '',
    volume.pipelines > 0
      ? plural(volume.pipelines, 'pipeline', 'pipelines')
      : '',
    volume.companies > 0
      ? plural(volume.companies, 'company', 'companies')
      : '',
    volume.contacts > 0
      ? source === 'attio'
        ? plural(volume.contacts, 'person', 'people')
        : plural(volume.contacts, 'contact', 'contacts')
      : '',
    volume.deals > 0 ? plural(volume.deals, 'deal', 'deals') : '',
    volume.folders > 0 ? plural(volume.folders, 'folder', 'folders') : '',
    volume.files > 0 ? plural(volume.files, 'file', 'files') : '',
  ].filter(Boolean);
  return parts.length > 0 ? parts.join(', ') : 'nothing';
}

export function planCounts(entries: ImportPlanEntry[]): ImportPlanCounts {
  const counts: ImportPlanCounts = {
    pages: 0,
    databases: 0,
    copy: 0,
    tasks: 0,
    skip: 0,
    hand: 0,
    deciding: 0,
  };
  for (const entry of entries) {
    if (
      entry.kind === 'database' ||
      entry.kind === 'project' ||
      entry.kind === 'pipeline' ||
      entry.kind === 'folder'
    )
      counts.databases += 1;
    else counts.pages += 1;
    counts[entry.decision ?? 'deciding'] += 1;
  }
  return counts;
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/**
 * e.g. "Notion shared 56 pages and 24 databases — importing 54 pages,
 * 18 databases (405 rows), 33 tasks · 6 skipped, 1 needs you".
 */
export function planSummary(
  counts: ImportPlanCounts,
  volume: ImportVolume,
  source: ImportDraft['source'] = 'notion'
): string {
  const shared = [
    counts.pages > 0 ? plural(counts.pages, ...scanUnits(source).items) : '',
    counts.databases > 0
      ? plural(counts.databases, ...scanUnits(source).groups)
      : '',
  ]
    .filter(Boolean)
    .join(' and ');
  const left = [
    counts.skip > 0 ? `${counts.skip} skipped` : '',
    counts.hand > 0
      ? `${counts.hand} ${counts.hand === 1 ? 'needs' : 'need'} you`
      : '',
  ]
    .filter(Boolean)
    .join(', ');
  return [
    shared ? `${sourceLabel(source)} shared ${shared}` : '',
    counts.deciding > 0
      ? 'Deciding what to import…'
      : `importing ${volumeLabel(volume, source)}`,
  ]
    .filter(Boolean)
    .join(' — ')
    .concat(left ? ` · ${left}` : '');
}

/** Progress counted from the plan rows, when the run reports another review. */
export function progressFromEntries(
  reviewId: string,
  entries: ImportPlanEntry[]
): ImportProgress {
  const pending = entries.filter(
    (entry) => entry.status === 'staged' && isWritten(entry.decision)
  );
  return {
    reviewId,
    status: null,
    errorKind: null,
    error: null,
    scanned: null,
    onTeam: true,
    counts: planCounts(entries),
    imported: entries.filter((entry) => entry.status === 'imported').length,
    waiting: pending.length,
    writing: entries.filter((entry) => entry.status === 'importing').length,
    failures: pending
      .filter((entry) => entry.error)
      .map((entry) => ({
        id: entry.id,
        title: entry.title,
        reason: entry.error ?? '',
      })),
    crm: null,
    drive: null,
  };
}

/**
 * The review item decides whether the plan was approved; once it was, the
 * run's status says how the write is going.
 */
export function importReviewPhase(
  review: Pick<Review, 'presentedAt'>,
  item: Pick<ReviewItem, 'status' | 'error'> | undefined,
  progress: ImportProgress | undefined
): ImportReviewPhase {
  if (review.presentedAt == null || !item) return { kind: 'preparing' };
  return match(item.status)
    .returnType<ImportReviewPhase>()
    .with('pending', () =>
      match(progress?.status ?? null)
        .returnType<ImportReviewPhase>()
        .with('running', () => ({ kind: 'planning' }))
        .with('failed', () => ({
          kind: 'planFailed',
          errorKind: progress?.errorKind ?? null,
        }))
        .with('ready', 'importing', 'completed', 'dismissed', null, () => ({
          kind: 'plan',
        }))
        .exhaustive()
    )
    .with('submitting', () => ({ kind: 'starting' }))
    .with('dismissed', () => ({
      kind: 'dismissed',
      planFailure:
        progress?.status === 'failed'
          ? { errorKind: progress.errorKind ?? null }
          : null,
    }))
    .with('unknown', () => ({ kind: 'unknown', error: item.error ?? null }))
    .with('completed', () =>
      match(progress?.status ?? null)
        .returnType<ImportReviewPhase>()
        .with('completed', () => ({ kind: 'completed' }))
        .with('dismissed', () => ({ kind: 'stopped' }))
        .with('failed', () => ({
          kind: 'failed',
          errorKind: progress?.errorKind ?? null,
        }))
        .with('importing', 'running', 'ready', () => ({ kind: 'importing' }))
        // Progress without a run status was counted from the rows because a
        // newer run replaced this one, so this run has finished.
        .with(null, () =>
          progress ? { kind: 'completed' } : { kind: 'importing' }
        )
        .exhaustive()
    )
    .exhaustive();
}

/** CRM sources import records (companies, contacts, deals), not items. */
export function isCrmSource(
  source: ImportDraft['source'] | undefined
): boolean {
  return source === 'hubspot' || source === 'attio';
}

/** Human label for the source in a saved review draft. */
export function sourceLabel(source: ImportDraft['source']): string {
  return match(source)
    .with('notion', () => 'Notion')
    .with('linear', () => 'Linear')
    .with('jira', () => 'Jira')
    .with('asana', () => 'Asana')
    .with('hubspot', () => 'HubSpot')
    .with('attio', () => 'Attio')
    .with('clickup', () => 'ClickUp')
    .with('google_drive', () => 'Google Drive')
    .exhaustive();
}

/** What a source's scan counts, singular and plural, in the source's own
 * words: Notion pages and databases, Linear and Jira issues, Asana tasks,
 * tracker projects, HubSpot and Attio records and pipelines. */
function scanUnits(source: ImportDraft['source']): {
  items: [string, string];
  groups: [string, string];
} {
  return match(source)
    .with('notion', () => ({
      items: ['page', 'pages'] as [string, string],
      groups: ['database', 'databases'] as [string, string],
    }))
    .with('linear', 'jira', 'clickup', () => ({
      items: ['issue', 'issues'] as [string, string],
      groups: ['project', 'projects'] as [string, string],
    }))
    .with('asana', () => ({
      items: ['task', 'tasks'] as [string, string],
      groups: ['project', 'projects'] as [string, string],
    }))
    .with('hubspot', 'attio', () => ({
      items: ['record', 'records'] as [string, string],
      groups: ['pipeline', 'pipelines'] as [string, string],
    }))
    .with('google_drive', () => ({
      items: ['item', 'items'] as [string, string],
      groups: ['folder', 'folders'] as [string, string],
    }))
    .exhaustive();
}

/** What a failed import's card says: a plain first line, then what happened. */
export type FailureCopy = {
  headline: string;
  /** `null` when the server recorded no kind (an older host). */
  detail: string | null;
  /** Reconnecting the source is the way out. */
  reconnect: boolean;
};

/** Copy for a plan or a write that failed with `errorKind`; never the raw error. */
export function failureCopy(
  stage: 'plan' | 'write',
  source: ImportDraft['source'],
  errorKind: RunErrorKind | null
): FailureCopy {
  const name = sourceLabel(source);
  const detail = match(errorKind)
    .returnType<string | null>()
    .with(
      'not_found',
      () =>
        `${name} said something in the plan is missing or isn’t shared with Macro.`
    )
    .with('forbidden', () => `${name} doesn’t let Macro read part of it.`)
    .with(
      'access_lost',
      () =>
        `${name} no longer accepts Macro’s connection. Reconnect ${name}, then plan the import again.`
    )
    .with(
      'connection_unavailable',
      () =>
        `Macro couldn’t use your ${name} connection. Reconnect ${name}, then plan the import again.`
    )
    .with(
      'not_connected',
      () => `${name} isn’t connected. Connect it, then plan the import again.`
    )
    .with(
      'rate_limited',
      () =>
        `${name} is limiting requests right now. Try again in a few minutes.`
    )
    .with(
      'project_quota',
      () => `Macro’s daily ${name} quota is used up. Try again tomorrow.`
    )
    .with('unreachable', () => `${name} couldn’t be reached. Try again later.`)
    .with(
      'usage_refused',
      () => 'The AI work to plan it was refused. Check your plan’s usage.'
    )
    .with(
      'interrupted',
      () =>
        'It stopped before it finished. Start it again to pick up what is left.'
    )
    .with('internal', () => 'Something went wrong on Macro’s side. Try again.')
    .with(null, () => null)
    .exhaustive();
  return {
    headline:
      stage === 'plan'
        ? "Couldn't plan this import."
        : "Couldn't finish this import.",
    detail,
    reconnect:
      errorKind === 'access_lost' || errorKind === 'connection_unavailable',
  };
}
