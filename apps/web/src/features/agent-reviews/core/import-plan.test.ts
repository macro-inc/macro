import { describe, expect, it } from 'vitest';
import {
  alreadyInMacro,
  alreadyInMacroSummary,
  buildPlanTree,
  crmTotals,
  EMPTY_IMPORT_DRAFT,
  failureCopy,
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
  setExcluded,
  setShared,
  sharingSummary,
  visiblePlanNodes,
  volumeLabel,
} from './import-plan';

const unshared = {
  sampleTitles: [],
  taskFields: null,
  shared: false,
  sharedReason: null,
  shareable: false,
  alreadyImported: null,
};

const entries: ImportPlanEntry[] = [
  {
    id: 'wiki',
    parentId: null,
    kind: 'page',
    title: 'Wiki',
    decision: 'copy',
    reason: null,
    rows: null,
    status: 'staged',
    error: null,
    ...unshared,
  },
  {
    id: 'roadmap',
    parentId: 'wiki',
    kind: 'database',
    title: 'Roadmap',
    decision: 'tasks',
    reason: 'Rows have a status and an owner',
    rows: 40,
    status: 'staged',
    error: null,
    ...unshared,
  },
  {
    id: 'q3',
    parentId: 'roadmap',
    kind: 'page',
    title: 'Q3',
    decision: 'copy',
    reason: null,
    rows: null,
    status: 'staged',
    error: null,
    ...unshared,
  },
  {
    id: 'scratch',
    parentId: 'wiki',
    kind: 'page',
    title: 'Scratch',
    decision: 'skip',
    reason: 'Empty page',
    rows: null,
    status: 'staged',
    error: null,
    ...unshared,
  },
  {
    id: 'billing',
    parentId: 'gone',
    kind: 'page',
    title: 'Billing',
    decision: 'hand',
    reason: 'Holds credentials',
    rows: null,
    status: 'staged',
    error: null,
    ...unshared,
  },
];

describe('buildPlanTree', () => {
  it('orders entries depth-first and treats a missing parent as a root', () => {
    const nodes = buildPlanTree(entries);
    expect(nodes.map((node) => [node.id, node.depth, node.childIds])).toEqual([
      ['wiki', 0, ['roadmap', 'scratch']],
      ['roadmap', 1, ['q3']],
      ['q3', 2, []],
      ['scratch', 1, []],
      ['billing', 0, []],
    ]);
  });

  it('places every entry of a parent cycle exactly once', () => {
    const nodes = buildPlanTree([
      { ...entries[0], id: 'a', parentId: 'b' },
      { ...entries[0], id: 'b', parentId: 'a' },
    ]);
    expect(nodes.map((node) => [node.id, node.depth])).toEqual([
      ['a', 0],
      ['b', 1],
    ]);
  });
});

describe('visiblePlanNodes', () => {
  it('hides everything under a collapsed node', () => {
    const nodes = buildPlanTree(entries);
    expect(
      visiblePlanNodes(nodes, new Set(['wiki'])).map((node) => node.id)
    ).toEqual(['wiki', 'billing']);
    expect(
      visiblePlanNodes(nodes, initiallyCollapsed(nodes)).map((node) => node.id)
    ).toEqual(['wiki', 'roadmap', 'scratch', 'billing']);
  });
});

describe('setExcluded', () => {
  it('leaves out the written objects below a node and brings them back', () => {
    const nodes = buildPlanTree(entries);
    const out = setExcluded(EMPTY_IMPORT_DRAFT, nodes, 'wiki', true);
    expect(out).toEqual({
      ...EMPTY_IMPORT_DRAFT,
      excluded: ['wiki', 'roadmap', 'q3'],
    });
    expect(importCount(entries, out.excluded)).toBe(0);
    const back = setExcluded(out, nodes, 'roadmap', false);
    expect(back).toEqual({ ...EMPTY_IMPORT_DRAFT, excluded: ['wiki'] });
    expect(importCount(entries, back.excluded)).toBe(2);
  });
});

describe('setShared', () => {
  const sharing = entries.map(
    (entry): ImportPlanEntry =>
      entry.kind === 'page'
        ? { ...entry, shared: true, shareable: true }
        : {
            ...entry,
            sharedReason: 'Personal notes',
          }
  );

  it('records only the choices that differ from the plan', () => {
    const nodes = buildPlanTree(sharing);
    const personal = setShared(EMPTY_IMPORT_DRAFT, nodes, 'wiki', false);
    // Roadmap is not shareable and Scratch is never written.
    expect(personal).toEqual({
      ...EMPTY_IMPORT_DRAFT,
      personal: ['wiki', 'q3'],
    });
    expect(nodes.map((node) => [node.id, isShared(node, personal)])).toEqual([
      ['wiki', false],
      ['roadmap', false],
      ['q3', false],
      ['scratch', true],
      ['billing', true],
    ]);
    expect(sharingSummary(sharing, personal, true)).toBe('3 only you');
    const back = setShared(personal, nodes, 'q3', true);
    expect(back).toEqual({ ...EMPTY_IMPORT_DRAFT, personal: ['wiki'] });
    expect(sharingSummary(sharing, back, true)).toBe(
      '1 shared with your team · 2 only you'
    );
    expect(setShared(back, nodes, 'wiki', true)).toEqual(EMPTY_IMPORT_DRAFT);
  });

  it('switches private rows to the team and leaves out excluded rows', () => {
    const shareable = entries.map((entry) => ({ ...entry, shareable: true }));
    const nodes = buildPlanTree(shareable);
    const shared = setShared(EMPTY_IMPORT_DRAFT, nodes, 'roadmap', true);
    expect(shared).toEqual({
      ...EMPTY_IMPORT_DRAFT,
      shared: ['roadmap', 'q3'],
    });
    expect(
      sharingSummary(shareable, { ...shared, excluded: ['wiki'] }, true)
    ).toBe('2 shared with your team');
    expect(
      sharingSummary(
        shareable,
        {
          ...shared,
          excluded: ['wiki', 'roadmap', 'q3'],
        },
        true
      )
    ).toBe('');
  });
});

describe('already in Macro', () => {
  const copy = (by: string) => ({
    by,
    entityId: `doc-${by}`,
    entityType: 'md',
  });
  const withCopies = entries.map(
    (entry): ImportPlanEntry =>
      entry.id === 'wiki'
        ? { ...entry, alreadyImported: copy('ana@acme.com') }
        : entry.id === 'q3'
          ? { ...entry, alreadyImported: copy('bo@acme.com') }
          : entry
  );

  it('leaves copies out of the tree and moves their children up', () => {
    const nodes = buildPlanTree(planTreeEntries(withCopies));
    expect(nodes.map((node) => [node.id, node.depth])).toEqual([
      ['roadmap', 0],
      ['scratch', 0],
      ['billing', 0],
    ]);
    const nested = buildPlanTree(
      planTreeEntries(
        entries.map((entry) =>
          entry.id === 'roadmap'
            ? { ...entry, alreadyImported: copy('ana@acme.com') }
            : entry
        )
      )
    );
    expect(nested.map((node) => [node.id, node.depth, node.parentId])).toEqual([
      ['wiki', 0, null],
      ['q3', 1, 'wiki'],
      ['scratch', 1, 'wiki'],
      ['billing', 0, 'gone'],
    ]);
  });

  it('counts only new objects in the import, and Notion still shared them all', () => {
    expect(importCount(withCopies, [])).toBe(1);
    expect(volumeLabel(importVolume(withCopies, []))).toBe('40 tasks');
    expect(planCounts(withCopies).pages).toBe(4);
    expect(alreadyInMacroSummary(withCopies)).toBe(
      '2 already in Macro (imported by ana@acme.com, bo@acme.com)'
    );
    expect(alreadyInMacroSummary(entries)).toBe('');
  });
});

describe('alreadyInMacro', () => {
  const company = (
    id: string,
    status: ImportPlanEntry['status'],
    error: string | null
  ): ImportPlanEntry => ({
    id,
    parentId: null,
    kind: 'company',
    title: id,
    decision: 'copy',
    reason: null,
    rows: null,
    status,
    error,
    ...unshared,
    alreadyImported: {
      by: 'teammate@example.com',
      entityId: `crm-${id}`,
      entityType: 'crm_company',
    },
  });

  it('leaves out a teammate copy whose own write was refused, and keeps a live one', () => {
    const planned = [
      company('acme', 'staged', null),
      company('hidden', 'staged', 'That CRM record is no longer available.'),
      company('linked', 'imported', null),
    ];

    expect(alreadyInMacro(planned).map((entry) => entry.id)).toEqual([
      'acme',
      'linked',
    ]);
    expect(alreadyInMacroSummary(planned)).toBe(
      '2 already in Macro (imported by teammate@example.com)'
    );
  });
});

describe('planSummary', () => {
  it('does not call an undecided plan an empty import', () => {
    const waiting = entries.map((entry) => ({ ...entry, decision: null }));
    const summary = planSummary(planCounts(waiting), importVolume(waiting, []));
    expect(summary).toContain('Deciding what to import');
    expect(summary).not.toContain('importing nothing');
  });

  it('names Asana items tasks, as Asana does', () => {
    const counts = { ...planCounts([]), pages: 9, databases: 5 };
    expect(planSummary(counts, importVolume([], []), 'asana')).toBe(
      'Asana shared 9 tasks and 5 projects — importing nothing'
    );
    expect(planSummary(counts, importVolume([], []), 'jira')).toBe(
      'Jira shared 9 issues and 5 projects — importing nothing'
    );
  });

  it('reads the plan size and decisions', () => {
    expect(planSummary(planCounts(entries), importVolume(entries, []))).toBe(
      'Notion shared 4 pages and 1 database — importing 2 pages, 40 tasks · 1 skipped, 1 needs you'
    );
  });
});

describe('importVolume', () => {
  it('counts every row a database or task list writes, without what was left out', () => {
    const database: ImportPlanEntry = {
      id: 'bugs',
      parentId: null,
      kind: 'database',
      title: 'Bugs',
      decision: 'copy',
      reason: null,
      rows: 405,
      status: 'staged',
      error: null,
      ...unshared,
    };
    const all = [...entries, database];
    expect(importVolume(all, [])).toEqual({
      projects: 0,
      pipelines: 0,
      companies: 0,
      contacts: 0,
      deals: 0,
      documents: 2,
      folders: 0,
      files: 0,
      databases: 1,
      rows: 405,
      taskLists: 1,
      tasks: 40,
    });
    expect(volumeLabel(importVolume(all, []))).toBe(
      '2 pages, 1 database (405 rows), 40 tasks'
    );
    expect(volumeLabel(importVolume(all, ['roadmap', 'bugs']))).toBe('2 pages');
    expect(volumeLabel(importVolume([], []))).toBe('nothing');
  });
});

describe('importReviewPhase', () => {
  const progress: ImportProgress = {
    reviewId: 'review',
    status: 'importing',
    errorKind: null,
    error: null,
    scanned: null,
    onTeam: true,
    counts: planCounts(entries),
    imported: 1,
    waiting: 1,
    writing: 1,
    failures: [],
    crm: null,
  };

  it('follows the review item until the plan is approved', () => {
    expect(
      importReviewPhase({ presentedAt: null }, undefined, undefined)
    ).toEqual({ kind: 'preparing' });
    expect(
      importReviewPhase(
        { presentedAt: 1 },
        { status: 'pending', error: null },
        progress
      )
    ).toEqual({ kind: 'plan' });
    expect(
      importReviewPhase(
        { presentedAt: 1 },
        { status: 'pending', error: null },
        { ...progress, status: 'running' }
      )
    ).toEqual({ kind: 'planning' });
    expect(
      importReviewPhase(
        { presentedAt: 1 },
        { status: 'dismissed', error: null },
        undefined
      )
    ).toEqual({ kind: 'dismissed', planFailure: null });
  });

  it('says planning failed, by its kind, before the plan was approved', () => {
    const pending = { status: 'pending', error: null } as const;
    expect(
      importReviewPhase({ presentedAt: 1 }, pending, {
        ...progress,
        status: 'failed',
        errorKind: 'access_lost',
      })
    ).toEqual({ kind: 'planFailed', errorKind: 'access_lost' });
    expect(
      importReviewPhase({ presentedAt: 1 }, pending, {
        ...progress,
        status: 'failed',
        errorKind: null,
      })
    ).toEqual({ kind: 'planFailed', errorKind: null });
  });

  it('keeps the planning failure on a dismissed review', () => {
    const dismissed = { status: 'dismissed', error: null } as const;
    expect(
      importReviewPhase({ presentedAt: 1 }, dismissed, {
        ...progress,
        status: 'failed',
        errorKind: 'connection_unavailable',
      })
    ).toEqual({
      kind: 'dismissed',
      planFailure: { errorKind: 'connection_unavailable' },
    });
    expect(
      importReviewPhase({ presentedAt: 1 }, dismissed, {
        ...progress,
        status: 'ready',
      })
    ).toEqual({ kind: 'dismissed', planFailure: null });
  });

  it('explains a write that failed by its kind', () => {
    expect(failureCopy('write', 'notion', 'interrupted')).toEqual({
      headline: "Couldn't finish this import.",
      detail:
        'It stopped before it finished. Start it again to pick up what is left.',
      reconnect: false,
    });
    expect(failureCopy('write', 'notion', 'access_lost')).toEqual({
      headline: "Couldn't finish this import.",
      detail:
        'Notion no longer accepts Macro’s connection. Reconnect Notion, then plan the import again.',
      reconnect: true,
    });
    expect(failureCopy('write', 'jira', null).detail).toBeNull();
  });

  it('explains each failure kind, offering a reconnect only for a lost connection', () => {
    expect(failureCopy('plan', 'notion', 'access_lost')).toEqual({
      headline: "Couldn't plan this import.",
      detail:
        'Notion no longer accepts Macro’s connection. Reconnect Notion, then plan the import again.',
      reconnect: true,
    });
    expect(failureCopy('plan', 'notion', 'connection_unavailable')).toEqual({
      headline: "Couldn't plan this import.",
      detail:
        'Macro couldn’t use your Notion connection. Reconnect Notion, then plan the import again.',
      reconnect: true,
    });
    expect(failureCopy('plan', 'linear', null)).toEqual({
      headline: "Couldn't plan this import.",
      detail: null,
      reconnect: false,
    });
    for (const kind of [
      'not_found',
      'forbidden',
      'not_connected',
      'rate_limited',
      'unreachable',
      'usage_refused',
      'interrupted',
      'internal',
    ] as const) {
      const copy = failureCopy('plan', 'notion', kind);
      expect(copy.reconnect, kind).toBe(false);
      expect(copy.detail, kind).toBeTruthy();
    }
  });

  it('follows the run once the plan is approved', () => {
    const completed: { status: 'completed'; error: null } = {
      status: 'completed',
      error: null,
    };
    expect(importReviewPhase({ presentedAt: 1 }, completed, progress)).toEqual({
      kind: 'importing',
    });
    expect(
      importReviewPhase({ presentedAt: 1 }, completed, {
        ...progress,
        status: 'dismissed',
      })
    ).toEqual({ kind: 'stopped' });
    expect(
      importReviewPhase({ presentedAt: 1 }, completed, {
        ...progress,
        status: 'failed',
        errorKind: 'interrupted',
      })
    ).toEqual({ kind: 'failed', errorKind: 'interrupted' });
    expect(
      importReviewPhase({ presentedAt: 1 }, completed, {
        ...progress,
        status: null,
      })
    ).toEqual({ kind: 'completed' });
    expect(importReviewPhase({ presentedAt: 1 }, completed, undefined)).toEqual(
      { kind: 'importing' }
    );
  });
});

describe('planning', () => {
  const running: ImportProgress = {
    reviewId: 'review',
    status: 'running',
    errorKind: null,
    error: null,
    scanned: { pages: 40, databases: 12 },
    onTeam: true,
    counts: planCounts([]),
    imported: 0,
    waiting: 0,
    writing: 0,
    failures: [],
    crm: null,
  };

  it('reads Notion until the plan is staged, then counts what is decided', () => {
    expect(planningStatus(running, [])).toBe(
      'Reading Notion: 40 pages, 12 databases'
    );
    expect(planningStatus({ ...running, scanned: null }, [])).toBe(
      'Reading Notion…'
    );
    const staged = entries.map((entry, index) =>
      index < 2 ? entry : { ...entry, decision: null }
    );
    expect(planningStatus(running, staged)).toBe(
      'Deciding what to import: 2 of 5 decided'
    );
    expect(planCounts(staged).deciding).toBe(3);
    expect(importVolume(staged, [])).toEqual({
      projects: 0,
      pipelines: 0,
      companies: 0,
      contacts: 0,
      deals: 0,
      documents: 1,
      folders: 0,
      files: 0,
      databases: 0,
      rows: 0,
      taskLists: 1,
      tasks: 40,
    });
  });

  it('says why nothing is shared without a team', () => {
    expect(sharingSummary(entries, EMPTY_IMPORT_DRAFT, false)).toBe(
      "3 only you — you're not on a team, so nothing is shared"
    );
  });
});

describe('planTotals', () => {
  it('totals the plan per kind and leaves empty kinds out', () => {
    const database: ImportPlanEntry = {
      id: 'bugs',
      parentId: null,
      kind: 'database',
      title: 'Bugs',
      decision: 'copy',
      reason: null,
      rows: 405,
      status: 'staged',
      error: null,
      ...unshared,
    };
    const copied: ImportPlanEntry = {
      ...database,
      id: 'crm',
      title: 'CRM',
      alreadyImported: {
        by: 'ana@acme.com',
        entityId: 'db',
        entityType: 'database',
      },
    };
    expect(planTotals([...entries, database, copied], [])).toEqual([
      { label: 'Documents', value: '2' },
      { label: 'Databases', value: '1 (405 rows)' },
      { label: 'Task lists', value: '1 (40 tasks)' },
      { label: 'Skipped', value: '1' },
      { label: 'Already in Macro', value: '1' },
    ]);
  });
});

it('counts tracker issues as tasks independently of their projects', () => {
  const tracker: ImportPlanEntry[] = [
    { ...entries[0], id: 'project', kind: 'project' },
    { ...entries[0], id: 'task', kind: 'task', parentId: 'project' },
  ];
  expect(importVolume(tracker, [])).toEqual({
    projects: 1,
    pipelines: 0,
    companies: 0,
    contacts: 0,
    deals: 0,
    documents: 0,
    folders: 0,
    files: 0,
    databases: 0,
    rows: 0,
    taskLists: 0,
    tasks: 1,
  });
  expect(importVolume(tracker, ['task']).tasks).toBe(0);
  expect(planTotals(tracker, [])).toEqual([
    { label: 'Projects', value: '1' },
    { label: 'Tasks', value: '1' },
  ]);
});

describe('initiallyCollapsed', () => {
  it('never hides a failed object under a collapsed parent', () => {
    const tree = buildPlanTree([
      { ...entries[0], id: 'home', parentId: null },
      { ...entries[0], id: 'handbook', parentId: 'home' },
      {
        ...entries[0],
        id: 'onboarding',
        parentId: 'handbook',
        error: "Notion couldn't be reached.",
      },
      { ...entries[0], id: 'notes', parentId: 'home' },
      { ...entries[0], id: 'draft', parentId: 'notes' },
    ]);
    const collapsed = initiallyCollapsed(tree);
    expect(collapsed.has('handbook')).toBe(false);
    expect(collapsed.has('notes')).toBe(true);
  });
});

it('including a parent does not opt in an external dependency below it', () => {
  const dependency: ImportPlanEntry = {
    ...entries[1],
    id: 'linked',
    parentId: 'wiki',
    decision: 'copy',
    linkedFrom: ['Wiki'],
  };
  const nodes = buildPlanTree([entries[0], dependency]);
  const draft = { ...EMPTY_IMPORT_DRAFT, excluded: ['wiki', 'linked'] };
  expect(setExcluded(draft, nodes, 'wiki', false).excluded).toEqual(['linked']);
  expect(setExcluded(draft, nodes, 'linked', false).excluded).toEqual(['wiki']);
});

describe('HubSpot plans', () => {
  it('totals CRM records per kind and lists owners and losses', () => {
    const crm: ImportPlanEntry[] = [
      { ...entries[0], id: 'pipeline', kind: 'pipeline' },
      { ...entries[0], id: 'company', kind: 'company' },
      { ...entries[0], id: 'contact', kind: 'contact', parentId: 'company' },
      { ...entries[0], id: 'deal', kind: 'deal', parentId: 'pipeline' },
      {
        ...entries[0],
        id: 'orphan',
        kind: 'deal',
        decision: 'skip',
        reason: 'It has no company.',
      },
    ];
    expect([
      ...planTotals(crm, ['contact'], 'hubspot'),
      ...crmTotals(
        {
          owners: 2,
          ownersMatched: 1,
          created: 3,
          linked: 1,
          losses: [
            { loss: 'owner_not_member', count: 25 },
            { loss: 'deal_without_company', count: 10 },
          ],
        },
        'hubspot'
      ),
    ]).toEqual([
      { label: 'Pipelines', value: '1' },
      { label: 'Companies', value: '1' },
      { label: 'Deals', value: '1' },
      { label: 'Skipped', value: '1' },
      { label: 'Owners matched', value: '1 of 2' },
      { label: 'Created', value: '3' },
      { label: 'Matched existing', value: '1' },
      { label: 'Owners not on your team', value: '25' },
      { label: 'Deals without a company', value: '10' },
    ]);
    expect(crmTotals(null, 'hubspot')).toEqual([]);
  });
});

describe('Attio plans', () => {
  it('calls contacts people and names its own losses', () => {
    const crm: ImportPlanEntry[] = [
      { ...entries[0], id: 'pipeline', kind: 'pipeline' },
      { ...entries[0], id: 'company', kind: 'company' },
      { ...entries[0], id: 'person', kind: 'contact', parentId: 'company' },
      { ...entries[0], id: 'deal', kind: 'deal', parentId: 'pipeline' },
    ];
    expect([
      ...planTotals(crm, [], 'attio'),
      ...crmTotals(
        {
          owners: 0,
          ownersMatched: 0,
          created: 0,
          linked: 0,
          losses: [
            { loss: 'deal_people', count: 4 },
            { loss: 'archived_stage', count: 2 },
            { loss: 'merged_contact', count: 1 },
          ],
        },
        'attio'
      ),
    ]).toEqual([
      { label: 'Pipelines', value: '1' },
      { label: 'Companies', value: '1' },
      { label: 'People', value: '1' },
      { label: 'Deals', value: '1' },
      { label: 'People linked to deals', value: '4' },
      { label: 'Deals in archived stages', value: '2' },
      { label: 'People merged by email', value: '1' },
    ]);
    expect(volumeLabel(importVolume(crm, []), 'attio')).toBe(
      '1 pipeline, 1 company, 1 person, 1 deal'
    );
  });

  it('counts deals with an unmapped owner as deals, beside workspace-member owners', () => {
    // Two deals owned by one API token: two deals, not two owners.
    expect(
      crmTotals(
        {
          owners: 1,
          ownersMatched: 1,
          created: 0,
          linked: 0,
          losses: [{ loss: 'owner_not_member', count: 2 }],
        },
        'attio'
      )
    ).toEqual([
      { label: 'Workspace-member owners matched', value: '1 of 1' },
      { label: 'Deals with an unmapped owner', value: '2' },
    ]);
  });
});

describe('Autodesk Fusion plans', () => {
  const fusion: ImportPlanEntry[] = [
    { ...entries[0], id: 'project', kind: 'folder', title: 'Robot arm' },
    {
      ...entries[0],
      id: 'gripper',
      kind: 'file',
      parentId: 'project',
      title: 'Gripper',
    },
    {
      ...entries[0],
      id: 'base',
      kind: 'file',
      parentId: 'project',
      title: 'Base',
    },
    {
      ...entries[0],
      id: 'render',
      kind: 'file',
      parentId: 'project',
      title: 'Render',
      decision: 'skip',
      reason: 'Too large to copy',
    },
  ];

  it('counts folders and files, with the files left in Fusion skipped', () => {
    expect(planTotals(fusion, [], 'fusion')).toEqual([
      { label: 'Folders', value: '1' },
      { label: 'Files', value: '2' },
      { label: 'Skipped', value: '1' },
    ]);
    expect(volumeLabel(importVolume(fusion, []), 'fusion')).toBe(
      '2 files, 1 folder'
    );
    expect(
      planSummary(planCounts(fusion), importVolume(fusion, []), 'fusion')
    ).toBe(
      'Autodesk Fusion shared 3 files and 1 folder — importing 2 files, 1 folder · 1 skipped'
    );
  });

  it('reads files and folders while planning', () => {
    const progress: ImportProgress = {
      reviewId: 'review',
      status: 'running',
      errorKind: null,
      error: null,
      scanned: { pages: 12, databases: 3 },
      onTeam: true,
      counts: planCounts([]),
      imported: 0,
      waiting: 0,
      writing: 0,
      failures: [],
      crm: null,
    };
    expect(planningStatus(progress, [], 'fusion')).toBe(
      'Reading Autodesk Fusion: 12 files, 3 folders'
    );
    expect(failureCopy('plan', 'fusion', 'forbidden').detail).toBe(
      'Autodesk Fusion doesn’t let Macro read part of it.'
    );
  });
});
