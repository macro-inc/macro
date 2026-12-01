import { usePropertyEntityDisplay } from '@property/hooks/usePropertyEntityDisplay';
import { queryReadyGate } from '@queries/gate';
import { ErrorBoundary, Suspense } from 'solid-js';
import {
  DatabaseMentionLabel,
  DatabaseMentionPlaceholder,
} from '../database/components/database-mention-label';
import { usePipelineRecordPreview } from './queries/pipeline-record-previews';

type PipelineRecordProps = {
  pipelineId: string;
  id: string;
  entityType: 'COMPANY' | 'CONTACT';
};

function ResolvedPipelineRecord(props: PipelineRecordProps) {
  const display = usePropertyEntityDisplay(
    () => props.id,
    () => props.entityType
  );
  // A record whose own read refuses the viewer (their CRM access is off) is
  // named through the pipeline holding the row, which grants its name only.
  const throughPipeline = () =>
    !display.isLoading() && !display.hasPreviewAccess();
  const pipelinePreview = usePipelineRecordPreview(
    () => props.pipelineId,
    () => props.id,
    throughPipeline
  );
  const name = () => {
    if (!throughPipeline()) return display.name();
    if (pipelinePreview.isPending) return 'Loading...';
    if (!queryReadyGate(pipelinePreview)) return display.name();
    return pipelinePreview.data?.name ?? display.name();
  };
  return (
    <DatabaseMentionLabel
      entityType={props.entityType}
      name={name()}
      icon={display.icon()}
    />
  );
}

/**
 * A pipeline row's company or person: its own preview, or the pipeline's
 * name for it when the viewer can't open the record. A lookup never suspends
 * the grid around it.
 */
export function PipelineRecordMentionValue(props: PipelineRecordProps) {
  const fallback = () => (
    <DatabaseMentionPlaceholder entityType={props.entityType} />
  );
  return (
    <ErrorBoundary fallback={fallback()}>
      <Suspense fallback={fallback()}>
        <ResolvedPipelineRecord {...props} />
      </Suspense>
    </ErrorBoundary>
  );
}
