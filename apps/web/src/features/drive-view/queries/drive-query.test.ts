import { NIL_UUID, type TagFacetContext } from '@app/features/soup/filters';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { describe, expect, it } from 'vitest';
import type { DriveSelection } from '../context/drive-source';
import { driveInputCases } from './drive-input-cases.fixtures';
import { buildDriveSoupInput } from './drive-query';

const facetContext: TagFacetContext = {
  tagPropertyDefinitionByOptionId: new Map([['urgent', 'tag-definition']]),
};

const selection: DriveSelection = {
  location: { kind: 'tab', tab: 'owned' },
  scope: 'default',
  sort: 'updated_at',
  search: '',
  facets: {},
};

type Tree = Record<string, unknown>;
const lit = (literal: Record<string, unknown>): Tree => ({ literal });
const and = (...trees: Tree[]) =>
  trees.reduce((left, right) => ({ and: { left, right } }));
const not = (tree: Tree): Tree => ({ not: tree });
const NOT_TASK = not(lit({ subType: 'TASK' }));

function request(
  selected: DriveSelection = selection,
  userId: string | null = 'me'
) {
  return buildDriveSoupInput({
    selection: selected,
    userId: userId ?? undefined,
    facetContext,
  });
}

describe('buildDriveSoupInput', () => {
  it('sends the first page and input key each Drive list sent before', () => {
    const cases = Object.entries(driveInputCases());
    expect(cases.length).toBeGreaterThan(100);
    for (const [name, options] of cases)
      expect(firstPageRecord(buildDriveSoupInput(options)), name).toEqual(
        recordedFirstPage(name)
      );
  });

  it('builds the owned/default document scope and page order', () => {
    const { filters, ...page } = request();

    expect(page).toEqual({
      limit: 100,
      expand: true,
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
    });
    expect(filters?.documentFilter).toEqual(
      and(NOT_TASK, lit({ isEmailAttachment: false }), lit({ owner: 'me' }))
    );
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
    expect(filters?.chatFilter).toEqual(lit({ chatId: NIL_UUID }));
    expect(filters?.projectFilter).toEqual(lit({ projectId: NIL_UUID }));
  });

  it('drops owned scoping outside default and maps attachment scope', () => {
    const all = request({ ...selection, scope: 'all' });
    expect(all.filters?.documentFilter).toEqual(NOT_TASK);

    const attachments = request({ ...selection, scope: 'attachments' });
    expect(attachments.filters?.documentFilter).toEqual(
      and(NOT_TASK, lit({ isEmailAttachment: true }))
    );
  });

  it('keeps shared exclusion when a creator facet is selected', () => {
    const shared = request({
      ...selection,
      location: { kind: 'tab', tab: 'shared' },
      facets: { 'created-by': ['creator-1'] },
    });

    expect(shared.filters?.documentFilter).toEqual(
      and(
        NOT_TASK,
        lit({ isEmailAttachment: false }),
        not(lit({ owner: 'me' })),
        lit({ owner: 'creator-1' })
      )
    );
  });

  it('matches nothing for an owner-dependent tab without a user', () => {
    expect(request(selection, null).filters?.documentFilter).toEqual(
      lit({ id: NIL_UUID })
    );
    const shared = request(
      { ...selection, location: { kind: 'tab', tab: 'shared' } },
      null
    );
    expect(shared.filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
  });

  it('allows only projects at the Drive root', () => {
    const { filters } = request({
      ...selection,
      location: { kind: 'folder', id: null },
    });

    expect(filters?.projectFilter).toBeUndefined();
    expect(filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
    expect(filters?.chatFilter).toEqual(lit({ chatId: NIL_UUID }));
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
  });

  it('scopes every supported folder entity type to its parent', () => {
    const folder = request({
      ...selection,
      location: { kind: 'folder', id: 'folder-1' },
    });
    const { filters } = folder;

    expect(filters?.documentFilter).toEqual(
      and(lit({ projectId: 'folder-1' }), lit({ isEmailAttachment: false }))
    );
    expect(filters?.chatFilter).toEqual(lit({ projectId: 'folder-1' }));
    expect(filters?.projectFilter).toEqual(lit({ projectId: 'folder-1' }));
    expect(filters?.emailFilter).toEqual({
      tree: lit({ projectId: 'folder-1' }),
    });
    expect(folder.emailView).toBe('ALL');
    expect(filters?.channelFilter).toEqual(lit({ channelId: NIL_UUID }));
  });

  it('combines type and tag facets with the base scope', () => {
    const { filters } = request({
      ...selection,
      facets: { type: ['file-pdf'], tags: ['urgent'] },
    });

    expect(JSON.stringify(filters?.documentFilter)).toContain(
      '"fileType":"pdf"'
    );
    expect(filters?.propertiesFilter).toEqual(
      lit({
        propertyDefinitionId: 'tag-definition',
        value: { selectOption: 'urgent' },
      })
    );
  });

  it('orders names ascending and every other sort newest first', () => {
    expect(request({ ...selection, sort: 'name' })).toMatchObject({
      sortMethod: 'NAME',
      sortDirection: 'ASC',
    });
    expect(request({ ...selection, sort: 'created_at' })).toMatchObject({
      sortMethod: 'CREATED_AT',
      sortDirection: 'DESC',
    });
  });

  it('drops the folder email target a name-sorted page cannot return', () => {
    const folder = {
      ...selection,
      location: { kind: 'folder', id: 'folder' },
    } satisfies DriveSelection;

    expect(request(folder).filters?.emailFilter).toEqual({
      tree: lit({ projectId: 'folder' }),
    });

    const byName = request({ ...folder, sort: 'name' });
    expect(byName.filters?.emailFilter).toBeUndefined();
    expect(byName.emailView).toBeUndefined();
    expect(byName.filters?.projectFilter).toEqual(lit({ projectId: 'folder' }));
    expect(byName.filters?.chatFilter).toEqual(lit({ projectId: 'folder' }));
  });

  it('sorts Recent by touch without email or channel trees', () => {
    const recent = request({
      ...selection,
      location: { kind: 'tab', tab: 'recent' },
      facets: { type: ['file-pdf'] },
    });

    expect(recent.sortMethod).toBe('TOUCHED_BY_ME');
    expect(recent.filters?.emailFilter).toBeUndefined();
    expect(recent.filters?.channelFilter).toBeUndefined();
    expect(JSON.stringify(recent.filters?.documentFilter)).toContain(
      '"fileType":"pdf"'
    );
  });
});
