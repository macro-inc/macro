import { NIL_UUID } from '@app/features/soup/filters';
import { describe, expect, it } from 'vitest';
import type { DriveSelection } from '../context/drive-source';
import type { DriveFacetContext } from '../filters/drive-facets';
import { buildDriveSearchRequest } from './drive-search';

const viewer = 'macro|viewer@example.com';

const facetContext: DriveFacetContext = {
  tagPropertyDefinitionByOptionId: new Map(),
  userId: viewer,
  myAgentIds: ['macro|agent-a@example.com', 'macro|agent-b@example.com'],
  teamAgentIds: [],
};

const owned: DriveSelection = {
  location: { kind: 'tab', tab: 'owned' },
  scope: 'default',
  sort: 'updated_at',
  search: 'plan',
  facets: {},
};

function documentOwners(
  selection: DriveSelection,
  allowCrossOwnerCreatorFilter?: boolean
) {
  return buildDriveSearchRequest({
    selection,
    userId: viewer,
    facetContext,
    query: 'plan',
    matchType: 'partial',
    allowCrossOwnerCreatorFilter,
  }).body.filters?.document_filters?.owners;
}

function emailAttachmentFilter(selection: DriveSelection) {
  return buildDriveSearchRequest({
    selection,
    userId: viewer,
    facetContext,
    query: 'plan',
    matchType: 'partial',
  }).body.filters?.document_filters?.is_email_attachment;
}

describe('buildDriveSearchRequest', () => {
  it('searches every file in a folder, and keeps auto-saved attachments out of the tabs', () => {
    const folder: DriveSelection = {
      ...owned,
      location: { kind: 'folder', id: 'folder-1' },
    };

    expect(emailAttachmentFilter(folder)).toBeUndefined();
    expect(emailAttachmentFilter({ ...folder, scope: 'attachments' })).toBe(
      true
    );
    expect(emailAttachmentFilter(owned)).toBe(false);
    expect(
      emailAttachmentFilter({
        ...owned,
        location: { kind: 'tab', tab: 'recent' },
      })
    ).toBe(false);
  });

  it('expands creator presets on My files across owners in the redesign', () => {
    expect(
      documentOwners(
        { ...owned, facets: { 'created-by': ['__my_agents__'] } },
        true
      )
    ).toEqual(['macro|agent-a@example.com', 'macro|agent-b@example.com']);
  });

  it('matches nothing when a creator preset names nobody', () => {
    expect(
      documentOwners(
        { ...owned, facets: { 'created-by': ['__team_agents__'] } },
        true
      )
    ).toEqual([NIL_UUID]);
  });

  it('keeps legacy My files to the viewer', () => {
    expect(documentOwners(owned)).toEqual([viewer]);
    expect(
      documentOwners({ ...owned, facets: { 'created-by': ['creator-1'] } })
    ).toEqual([NIL_UUID]);
    expect(
      documentOwners({ ...owned, facets: { 'created-by': ['__me__'] } })
    ).toEqual([viewer]);
  });

  it('expands presets to other owners on Shared with me', () => {
    expect(
      documentOwners({
        ...owned,
        location: { kind: 'tab', tab: 'shared' },
        facets: { 'created-by': ['__me__', '__my_agents__'] },
      })
    ).toEqual(['macro|agent-a@example.com', 'macro|agent-b@example.com']);
  });
});
