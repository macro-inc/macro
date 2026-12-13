import type { PropertyOption } from '@service-properties/generated/schemas/propertyOption';
import { describe, expect, it } from 'vitest';
import {
  addStatus,
  canAddStatus,
  canDeleteStatus,
  catalogOptions,
  deleteStatus,
  draftFromOptions,
  editStatus,
  isStatusDraftValid,
  MAX_ACTIVE_CUSTOM_STATUSES,
  moveStatus,
  placeStatus,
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
