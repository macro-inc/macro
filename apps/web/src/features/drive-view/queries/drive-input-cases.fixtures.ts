import type { TagFacetContext } from '@app/features/soup/filters';
import type { DriveSelection } from '../context/drive-source';
import type { DriveLocation, DriveScope, DriveSort } from '../core/types';
import type { BuildDriveQueryOptions } from './drive-query';

const FOLDER = '00000000-0000-4000-800d-0000000000f1';
const VIEWER = 'macro|viewer@example.com';

const facetContext: TagFacetContext = {
  tagPropertyDefinitionByOptionId: new Map([
    ['00000000-0000-4000-800d-0000000000a1', 'tag-definition'],
  ]),
};

const LOCATIONS: Record<string, DriveLocation> = {
  owned: { kind: 'tab', tab: 'owned' },
  recent: { kind: 'tab', tab: 'recent' },
  shared: { kind: 'tab', tab: 'shared' },
  root: { kind: 'folder', id: null },
  folder: { kind: 'folder', id: FOLDER },
};
const SCOPES: DriveScope[] = ['default', 'all', 'attachments'];
const SORTS: DriveSort[] = ['updated_at', 'created_at', 'viewed_at', 'name'];

const selection = (
  location: DriveLocation,
  scope: DriveScope,
  sort: DriveSort,
  facets: DriveSelection['facets'] = {}
): DriveSelection => ({ location, scope, sort, search: '', facets });

/**
 * Drive list inputs over every location, scope and sort, with and without a
 * viewer, and with type, creator and tag facets, by case name.
 */
export function driveInputCases(): Record<string, BuildDriveQueryOptions> {
  const cases: Record<string, BuildDriveQueryOptions> = {};
  for (const [name, location] of Object.entries(LOCATIONS)) {
    for (const scope of SCOPES) {
      for (const sort of SORTS) {
        const key = `drive.${name}.${scope}.${sort}`;
        cases[key] = {
          selection: selection(location, scope, sort),
          userId: VIEWER,
          facetContext,
        };
        cases[`${key}.no-user`] = {
          selection: selection(location, scope, sort),
          userId: undefined,
          facetContext,
        };
      }
    }
    cases[`drive.${name}.facets`] = {
      selection: selection(location, 'default', 'updated_at', {
        type: ['file-pdf', 'file-code'],
        'created-by': [VIEWER, '00000000-0000-4000-800d-0000000000b1'],
        tags: ['00000000-0000-4000-800d-0000000000a1', 'untracked'],
      }),
      userId: VIEWER,
      facetContext,
    };
  }
  return cases;
}
