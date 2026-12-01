import { useGlobalBlockOrchestrator } from '@components/app/GlobalAppState';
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
  const orchestrator = useGlobalBlockOrchestrator();
  async function open(reference: ProjectReference, newSplit: boolean) {
    await Telemetry.span('project.reference.open', async (span) => {
      span.setAttr('project_reference.kind', reference.kind);
      span.setAttr('project_reference.row_id', reference.rowId);
      if (reference.kind === 'database_row') {
        openWithSplit(
          { type: 'database', id: reference.databaseId },
          { preferNewSplit: newSplit }
        );
        // The split takes no row; the database opens it once it has mounted.
        const handle = await orchestrator.getBlockHandle(
          reference.databaseId,
          'database'
        );
        span.setAttr('project_reference.row_opened', handle !== undefined);
        await handle?.goToLocationFromParams({
          tableId: reference.tableId,
          rowId: reference.rowId,
        });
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
