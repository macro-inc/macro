import { usePropertyEntityDisplay } from '@property/hooks/usePropertyEntityDisplay';
import { queryReadyGate } from '@queries/gate';
import { Skeleton } from '@ui/components/Skeleton';
import { type Accessor, ErrorBoundary, Show, Suspense } from 'solid-js';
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

/**
 * A pipeline row's company or person, named by its own preview or, when the
 * viewer can't open the record, by the pipeline holding the row. `name` is
 * undefined while that pipeline read is pending.
 */
export function usePipelineRecordDisplay(
  pipelineId: Accessor<string>,
  id: Accessor<string>,
  entityType: Accessor<'COMPANY' | 'CONTACT'>
) {
  const display = usePropertyEntityDisplay(id, entityType);
  // A record whose own read refuses the viewer (their CRM access is off) is
  // named through the pipeline holding the row, which grants its name only.
  const throughPipeline = () =>
    !display.isLoading() && !display.hasPreviewAccess();
  const pipelinePreview = usePipelineRecordPreview(
    pipelineId,
    id,
    throughPipeline
  );
  const name = (): string | undefined => {
    if (!throughPipeline()) return display.name();
    if (pipelinePreview.isPending) return undefined;
    if (!queryReadyGate(pipelinePreview)) return display.name();
    return pipelinePreview.data?.name ?? display.name();
  };
  return { name, icon: display.icon };
}

function ResolvedPipelineRecord(props: PipelineRecordProps) {
  const record = usePipelineRecordDisplay(
    () => props.pipelineId,
    () => props.id,
    () => props.entityType
  );
  return (
    <Show
      when={record.name()}
      fallback={<Skeleton.Chip label="Loading record" />}
    >
      {(name) => (
        <DatabaseMentionLabel
          entityType={props.entityType}
          name={name()}
          icon={record.icon()}
        />
      )}
    </Show>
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
