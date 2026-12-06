import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { MobilePipelineAddEntry } from './views/mobile/pipeline-add-entry';
import { PipelineAddEntryButton } from './views/pipeline-add-entry';

/**
 * Generic pipeline entry creation: a toolbar button on desktop, and the
 * floating `+ Entry` pill on touch with CRM access (keeping the toolbar
 * button for members without CRM access on a shared pipeline).
 */
export function PipelineAddEntry(props: {
  canEdit: boolean;
  canAccess: boolean;
  onCreate: () => void;
}) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <PipelineAddEntryButton
          canEdit={props.canEdit}
          onCreate={props.onCreate}
        />
      }
    >
      <MobilePipelineAddEntry
        canEdit={props.canEdit}
        canAccess={props.canAccess}
        onCreate={props.onCreate}
      />
    </Show>
  );
}
