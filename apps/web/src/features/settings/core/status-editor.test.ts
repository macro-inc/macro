import type { PropertyOption } from '@service-properties/generated/schemas/propertyOption';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createStatusCard } from '../primitives/create-status-card';
import {
  createStatusPage,
  createStatusPageLeave,
} from '../primitives/create-status-page';
import type { StatusCatalogBinding } from '../primitives/status-catalog-adapter';
import { statusDropTarget } from './status-drop';
import {
  addStatus,
  canAddStatus,
  canChangeCategory,
  canDeleteStatus,
  catalogOptions,
  categoryChangeBlock,
  changedStatusIds,
  deleteStatus,
  draftFromOptions,
  editStatus,
  hasStatusChanges,
  isStatusDraftValid,
  MAX_ACTIVE_CUSTOM_STATUSES,
  moveStatus,
  placeStatus,
  rebaseStatusDraft,
  type StatusChanges,
  type StatusDraft,
  statusChanges,
} from './status-editor';

const option = (
  id: string,
  name: string,
  group: string,
  extra: Partial<PropertyOption> = {}
): PropertyOption => ({
  id,
  property_definition_id: 'status',
  display_order: 0,
  value: { type: 'string', value: name },
  color: null,
  group,
  source_option_id: null,
  created_at: '',
  updated_at: '',
  ...extra,
});

const saved = draftFromOptions([
  option('done', 'Done', 'completed'),
  option('todo', 'Todo', 'unstarted', { source_option_id: 'system-todo' }),
  option('next', 'Next', 'unstarted'),
  option('old', 'Old', 'started', { archived: true }),
]);

describe('status editor', () => {
  it('lists active statuses by category and leaves archived ones out', () => {
    expect(saved.map((status) => status.id)).toEqual(['todo', 'next', 'done']);
  });

  it('keeps the last Unstarted and Completed status', () => {
    expect(canDeleteStatus(saved, 'todo')).toBe(true);
    expect(canDeleteStatus(saved, 'done')).toBe(false);
    expect(isStatusDraftValid(deleteStatus(saved, 'done'))).toBe(false);
  });

  it('needs a unique name, ignoring case', () => {
    expect(
      isStatusDraftValid(editStatus(saved, 'next', { label: 'TODO' }))
    ).toBe(false);
    expect(isStatusDraftValid(editStatus(saved, 'next', { label: ' ' }))).toBe(
      false
    );
  });

  it('stops adding at the custom status limit', () => {
    // `done` is custom too; `todo` is a copy and does not count.
    const full = Array.from({ length: MAX_ACTIVE_CUSTOM_STATUSES - 1 }).reduce(
      (draft: typeof saved, _, index) =>
        addStatus(draft, 'started', `new-${index}`),
      deleteStatus(saved, 'next')
    );
    expect(canAddStatus(full)).toBe(false);
    expect(canAddStatus(deleteStatus(full, 'new-0'))).toBe(true);
  });

  it('moves a saved status only within its category', () => {
    expect(moveStatus(saved, 'next', -1).map((status) => status.id)).toEqual([
      'next',
      'todo',
      'done',
    ]);
    expect(placeStatus(saved, 'next', 'started', 0)).toBe(saved);
    const added = addStatus(saved, 'started', 'fresh');
    expect(
      placeStatus(added, 'fresh', 'canceled', 0).find(
        (status) => status.id === 'fresh'
      )?.category
    ).toBe('canceled');
  });

  it('turns a draft into creates, edits, archives and an order', () => {
    const draft = moveStatus(
      editStatus(
        editStatus(
          addStatus(deleteStatus(saved, 'todo'), 'started', 'new'),
          'new',
          {
            label: ' Doing ',
          }
        ),
        'next',
        { color: '#112233' }
      ),
      'next',
      1
    );
    expect(statusChanges(saved, draft)).toEqual({
      created: [
        expect.objectContaining({
          id: 'new',
          label: 'Doing',
          category: 'started',
        }),
      ],
      updated: [{ id: 'next', color: '#112233' }],
      archived: ['todo'],
      order: ['next', 'new', 'done'],
    });
    expect(statusChanges(saved, saved)).toEqual({
      created: [],
      updated: [],
      archived: [],
      order: null,
    });
  });
});

describe('catalog options', () => {
  const team = (teamId: string) => ({
    scope: 'team' as const,
    team_id: teamId,
  });
  const builtIns = [
    option('system-todo', 'Not Started', 'unstarted'),
    option('system-done', 'Completed', 'completed'),
  ];
  const ownsTeam = (teamId: string) => (candidate: PropertyOption) =>
    candidate.owner?.scope === 'team' && candidate.owner.team_id === teamId;

  it('shows the built-ins a catalog has not copied, standing for their copies', () => {
    const custom = option('queued', 'Queued', 'unstarted', {
      owner: team('a'),
    });
    const listed = catalogOptions([...builtIns, custom], ownsTeam('a'));
    expect(
      listed.map((status) => [status.id, status.source_option_id])
    ).toEqual([
      ['system-todo', 'system-todo'],
      ['system-done', 'system-done'],
      ['queued', null],
    ]);
    // A built-in does not count against the custom status limit.
    expect(canAddStatus(draftFromOptions(listed))).toBe(true);
  });

  it('shows a copied catalog its copies instead of the built-ins', () => {
    const copies = [
      option('todo-copy', 'Todo', 'unstarted', {
        owner: team('a'),
        source_option_id: 'system-todo',
      }),
      option('done-copy', 'Shipped', 'completed', {
        owner: team('a'),
        source_option_id: 'system-done',
      }),
    ];
    const other = option('elsewhere', 'Elsewhere', 'started', {
      owner: team('b'),
    });
    expect(
      catalogOptions([...builtIns, ...copies, other], ownsTeam('a')).map(
        (status) => status.id
      )
    ).toEqual(['todo-copy', 'done-copy']);
  });
});

describe('a statuses card draft', () => {
  it('is unchanged by a new row until it has a name, and saves without blank rows', () => {
    const added = addStatus(saved, 'started', 'blank');
    expect(hasStatusChanges(saved, added)).toBe(false);
    expect(changedStatusIds(saved, added).size).toBe(0);
    expect(isStatusDraftValid(added)).toBe(true);
    expect(statusChanges(saved, added).created).toEqual([]);

    const named = editStatus(added, 'blank', { label: 'QA' });
    expect(hasStatusChanges(saved, named)).toBe(true);
    expect([...changedStatusIds(saved, named)]).toEqual(['blank']);
  });

  it('neither marks a name that differs only by spaces nor keeps the last status for a blank row', () => {
    expect(
      changedStatusIds(saved, editStatus(saved, 'next', { label: 'Next ' }))
        .size
    ).toBe(0);
    expect(
      canDeleteStatus(addStatus(saved, 'completed', 'blank'), 'done')
    ).toBe(false);
  });

  it('marks a moved row, and not the neighbours of a deleted one', () => {
    expect(changedStatusIds(saved, moveStatus(saved, 'next', -1))).toEqual(
      new Set(['todo', 'next'])
    );
    expect(changedStatusIds(saved, deleteStatus(saved, 'todo')).size).toBe(0);
  });

  it('moves only an unsaved row to another category, by arrow key past its category’s end', () => {
    const added = addStatus(saved, 'started', 'fresh');
    expect(canChangeCategory(added, 'fresh')).toBe(true);
    expect(canChangeCategory(added, 'next')).toBe(false);

    const down = moveStatus(added, 'fresh', 1);
    expect(down.find((status) => status.id === 'fresh')?.category).toBe(
      'completed'
    );
    expect(down.map((status) => status.id)).toEqual([
      'todo',
      'next',
      'fresh',
      'done',
    ]);
    const up = moveStatus(added, 'fresh', -1);
    expect(up.map((status) => status.id)).toEqual([
      'todo',
      'next',
      'fresh',
      'done',
    ]);
    expect(up.find((status) => status.id === 'fresh')?.category).toBe(
      'unstarted'
    );

    // A saved row stays put at its category's edge.
    expect(moveStatus(saved, 'todo', -1)).toBe(saved);
  });

  it('says why a status cannot change category', () => {
    expect(categoryChangeBlock(saved, 'todo')).toBe('saved');
    const added = editStatus(addStatus(saved, 'completed', 'fresh'), 'fresh', {
      label: 'Shipped',
    });
    expect(categoryChangeBlock(added, 'fresh')).toBeUndefined();
    // With the saved Completed status gone, the new one must stay.
    const alone = deleteStatus(added, 'done');
    expect(categoryChangeBlock(alone, 'fresh')).toBe('required');
    expect(canChangeCategory(alone, 'fresh')).toBe(false);
  });
});

describe('a draft over a catalog that changed meanwhile', () => {
  const builtIns = draftFromOptions(
    catalogOptions(
      [
        option('system-todo', 'Not Started', 'unstarted'),
        option('system-done', 'Completed', 'completed'),
      ],
      () => false
    )
  );

  it('keeps editing the copies a first built-in edit made, instead of archiving them', () => {
    const edited = addStatus(
      editStatus(builtIns, 'system-todo', { label: 'To do' }),
      'started',
      'fresh'
    );
    // The rename saved, switching the catalog to its copies; the create failed.
    const copies = draftFromOptions([
      option('todo-copy', 'To do', 'unstarted', {
        source_option_id: 'system-todo',
      }),
      option('done-copy', 'Completed', 'completed', {
        source_option_id: 'system-done',
      }),
    ]);
    const rebased = rebaseStatusDraft(
      builtIns,
      editStatus(edited, 'fresh', { label: 'Doing' }),
      copies
    );
    expect(statusChanges(copies, rebased)).toEqual({
      created: [expect.objectContaining({ id: 'fresh', label: 'Doing' })],
      updated: [],
      archived: [],
      order: ['todo-copy', 'fresh', 'done-copy'],
    });
  });

  it('keeps a status saved elsewhere and drops one archived elsewhere', () => {
    const edited = editStatus(saved, 'next', { label: 'Soon' });
    const now = draftFromOptions([
      option('todo', 'Todo', 'unstarted', { source_option_id: 'system-todo' }),
      option('next', 'Next', 'unstarted'),
      option('elsewhere', 'Elsewhere', 'started'),
    ]);
    const rebased = rebaseStatusDraft(saved, edited, now);
    expect(rebased.map((status) => status.id)).toEqual([
      'todo',
      'next',
      'elsewhere',
    ]);
    expect(statusChanges(now, rebased)).toEqual({
      created: [],
      updated: [{ id: 'next', name: 'Soon' }],
      archived: [],
      order: null,
    });
  });

  it('marks a saved new status as no longer new', () => {
    const edited = editStatus(addStatus(saved, 'started', 'fresh'), 'fresh', {
      label: 'Doing',
    });
    const now = draftFromOptions([
      option('todo', 'Todo', 'unstarted', { source_option_id: 'system-todo' }),
      option('next', 'Next', 'unstarted'),
      option('fresh', 'Doing', 'started'),
      option('done', 'Done', 'completed'),
    ]);
    const rebased = rebaseStatusDraft(saved, edited, now);
    expect(canChangeCategory(rebased, 'fresh')).toBe(false);
    expect(hasStatusChanges(now, rebased)).toBe(false);
  });
});

describe('a dragged status row', () => {
  const layout = {
    rows: [
      { id: 'a', category: 'unstarted' as const, top: 100, bottom: 140 },
      { id: 'b', category: 'started' as const, top: 200, bottom: 240 },
      { id: 'c', category: 'started' as const, top: 242, bottom: 282 },
    ],
    categories: [
      { category: 'unstarted' as const, top: 76, bottom: 140 },
      { category: 'started' as const, top: 176, bottom: 282 },
      { category: 'completed' as const, top: 298, bottom: 362 },
    ],
  };

  it('lands between the rows it is over', () => {
    expect(
      statusDropTarget({
        ...layout,
        id: 'b',
        y: 270,
        category: 'started',
        canChangeCategory: false,
      })
    ).toEqual({ category: 'started', index: 1, refused: false });
  });

  it('takes the nearest category while crossing the gap between two', () => {
    expect(
      statusDropTarget({
        ...layout,
        id: 'a',
        y: 150,
        category: 'unstarted',
        canChangeCategory: true,
      })
    ).toEqual({ category: 'unstarted', index: 0, refused: false });
    expect(
      statusDropTarget({
        ...layout,
        id: 'a',
        y: 170,
        category: 'unstarted',
        canChangeCategory: true,
      })
    ).toEqual({ category: 'started', index: 0, refused: false });
  });

  it('joins another category only where allowed, and otherwise holds its place', () => {
    expect(
      statusDropTarget({
        ...layout,
        id: 'b',
        y: 120,
        category: 'started',
        canChangeCategory: true,
      })
    ).toEqual({ category: 'unstarted', index: 0, refused: false });
    expect(
      statusDropTarget({
        ...layout,
        id: 'a',
        y: 220,
        category: 'unstarted',
        canChangeCategory: false,
      })
    ).toEqual({ category: 'unstarted', index: 0, refused: true });
  });
});

/** A catalog in memory: `fails` makes its saves throw, `sent` keeps what they sent. */
function memoryCatalog() {
  const [current, setCurrent] = createSignal<StatusDraft>(saved);
  const state = { fails: false, sent: [] as StatusChanges[] };
  let release: (() => void) | undefined;
  const binding: StatusCatalogBinding = {
    loading: () => false,
    failed: () => false,
    retry: async () => undefined,
    saved: current,
    canEdit: () => true,
    save: async (changes) => {
      if (release) await new Promise<void>((resolve) => (release = resolve));
      if (state.fails) throw new Error('refused');
      state.sent.push(changes);
      setCurrent(
        current().map((status) => {
          const update = changes.updated.find((row) => row.id === status.id);
          return update?.name ? { ...status, label: update.name } : status;
        })
      );
    },
  };
  return {
    binding,
    state,
    /** Hold the next saves until `resume` is called. */
    hold: () => {
      release = () => {};
    },
    resume: () => {
      const resolve = release;
      release = undefined;
      resolve?.();
    },
  };
}

function statusPage() {
  return createRoot((dispose) => {
    const catalog = memoryCatalog();
    const card = createStatusCard({
      target: 'personal',
      catalog: catalog.binding,
    });
    const page = createStatusPage();
    page.register(card);
    const leave = createStatusPageLeave(page);
    return { catalog, card, page, leave, dispose };
  });
}

describe('a statuses card and its page', () => {
  it('saves without blank rows, and a failed save keeps the draft with its error', async () => {
    const { catalog, card, dispose } = statusPage();
    const blank = card.actions.add('started');
    expect(blank).toBeDefined();
    expect(card.dirty()).toBe(false);

    card.actions.rename('next', 'Soon');
    catalog.state.fails = true;
    await card.save();
    expect(card.draft().find((status) => status.id === 'next')?.label).toBe(
      'Soon'
    );
    expect(card.error()).toBe('Could not save your task statuses.');

    catalog.state.fails = false;
    await card.save();
    expect(catalog.state.sent).toEqual([
      {
        created: [],
        updated: [{ id: 'next', name: 'Soon' }],
        archived: [],
        order: null,
      },
    ]);
    expect(card.dirty()).toBe(false);
    expect(card.error()).toBeUndefined();

    card.actions.rename('todo', 'Later');
    card.actions.rename('todo', 'Todo');
    expect(card.dirty()).toBe(false);
    dispose();
  });

  it('asks before leaving: Keep editing stays, a failed Save keeps the dialog, Discard leaves', async () => {
    const { catalog, card, leave, page, dispose } = statusPage();
    expect(leave.requestLeave()).toBe(true);

    card.actions.rename('next', 'Soon');
    const kept = leave.requestLeave();
    expect(leave.open()).toBe(true);
    leave.keepEditing();
    expect(await kept).toBe(false);
    expect(card.draft().find((status) => status.id === 'next')?.label).toBe(
      'Soon'
    );

    const saving = leave.requestLeave();
    catalog.state.fails = true;
    await leave.save(page.save);
    expect(leave.open()).toBe(true);
    expect(leave.error()).toBe('Could not save your task statuses.');

    catalog.state.fails = false;
    await leave.save(page.save);
    expect(await saving).toBe(true);
    expect(leave.open()).toBe(false);
    expect(card.dirty()).toBe(false);

    card.actions.rename('todo', 'Discarded');
    const discarded = leave.requestLeave();
    leave.discard();
    expect(await discarded).toBe(true);
    expect(card.draft().find((status) => status.id === 'todo')?.label).toBe(
      'Todo'
    );
    dispose();
  });

  it('explains an invalid draft, and frees the dialog when a newer navigation overtakes its save', async () => {
    const { catalog, card, leave, page, dispose } = statusPage();
    card.actions.rename('next', '');
    const blank = leave.requestLeave(new AbortController().signal);
    await leave.save(page.save);
    expect(leave.error()).toBe(
      'Give every status a name, used once in this list.'
    );
    leave.keepEditing();
    expect(await blank).toBe(false);

    card.actions.rename('next', 'Soon');
    const first = leave.requestLeave(new AbortController().signal);
    catalog.hold();
    const saving = leave.save(page.save);
    expect(leave.saving()).toBe(true);
    const second = leave.requestLeave(new AbortController().signal);
    expect(await first).toBe(false);
    expect(second).toBe(false);
    catalog.state.fails = true;
    catalog.resume();
    await saving;
    expect(leave.saving()).toBe(false);

    const third = leave.requestLeave(new AbortController().signal);
    expect(leave.open()).toBe(true);
    leave.discard();
    expect(await third).toBe(true);
    dispose();
  });
});
