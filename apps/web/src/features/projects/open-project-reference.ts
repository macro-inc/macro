import {
  databaseDetailSearch,
  databaseDetailSearchCodec,
} from '@app/features/block-database/database-route';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import type { ProjectReference } from './core/project-reference';

/**
 * A host action, deliberately outside the reusable feature layers: a row a
 * project lists opens where it lives. A deal opens on its company's (or
 * contact's) page, where its Pipelines card shows it; a generic pipeline's
 * row opens its pipeline; any other row opens in its database at the row.
 * Customers' routes load with the first open, not with every project.
 */
export function createProjectReferenceNavigation() {
  const { openWithSplit } = useSplitLayout();
  async function open(reference: ProjectReference, newSplit: boolean) {
    await Telemetry.span('project.reference.open', async (span) => {
      span.setAttr('project_reference.kind', reference.kind);
      span.setAttr('project_reference.row_id', reference.rowId);
      if (reference.kind === 'database_row') {
        // Through the router, so the database shows the row wherever it opens:
        // in place, in a new split, or in a split already showing it.
        openWithSplit(
          { type: 'database', id: reference.databaseId },
          {
            preferNewSplit: newSplit,
            search: {
              [databaseDetailSearch.namespace]:
                databaseDetailSearchCodec.serialize({
                  tableId: reference.tableId,
                  viewId: '',
                  rowId: reference.rowId,
                }),
            },
          }
        );
        return;
      }
      const { crmPipelineContent, crmRecordContent } = await import(
        '@app/features/crm/crm-hosted-content'
      );
      openWithSplit(
        reference.record
          ? crmRecordContent(reference.record)
          : crmPipelineContent(reference.pipelineId),
        { preferNewSplit: newSplit }
      );
    });
  }
  return (reference: ProjectReference, newSplit: boolean) =>
    fireAndForget(open(reference, newSplit), 'projects');
}
