import type { SplitLocation } from '@app/lib/split-router';
import { paneRoute } from '@app/routes/app-route';
import type { SplitContent } from '@components/app/split-layout/layoutManager';
import { crmPeopleSearch, crmRecordSearch } from './crm-route';

/** Customers showing the list for `record` (Companies or People). */
export function crmListLocation(record: 'company' | 'contact'): SplitLocation {
  return {
    route: paneRoute({ id: 'view-companies', params: {} }),
    search: record === 'contact' ? crmPeopleSearch : {},
  };
}

export function crmListContent(record: 'company' | 'contact'): SplitContent {
  return {
    type: 'component',
    id: 'companies',
    entryMetadata: crmListLocation(record),
  };
}

/** Customers showing `pipelineId`, without mounting a legacy pipeline block. */
export function crmPipelineContent(pipelineId: string): SplitContent {
  return {
    type: 'component',
    id: 'companies',
    entryMetadata: {
      route: paneRoute(
        { id: 'view-companies', params: {} },
        { id: 'companies-pipeline', params: { pipelineId } }
      ),
    },
  };
}

/** Customers showing a record without carrying a source list tab onto an already-open split. */
export function crmRecordYieldContent(record: {
  type: 'company' | 'contact';
  id: string;
}): SplitContent {
  return {
    type: 'component',
    id: 'companies',
    entryMetadata: {
      route: paneRoute(
        { id: 'view-companies', params: {} },
        {
          id: 'companies-record',
          params: { recordType: record.type, recordId: record.id },
        }
      ),
      search: {},
    },
  };
}

/** Customers showing a record, scrolled to `commentId` in its Discussion. */
export function crmRecordContent(
  record: { type: 'company' | 'contact'; id: string },
  commentId?: string
): SplitContent {
  return {
    type: 'component',
    id: 'companies',
    entryMetadata: {
      route: paneRoute(
        { id: 'view-companies', params: {} },
        {
          id: 'companies-record',
          params: { recordType: record.type, recordId: record.id },
        }
      ),
      search: {
        ...(record.type === 'contact' ? crmPeopleSearch : {}),
        ...(commentId
          ? {
              [crmRecordSearch.namespace]: {
                commentId: [commentId],
                seek: [crypto.randomUUID()],
              },
            }
          : {}),
      },
    },
  };
}
