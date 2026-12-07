import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import type { CrmAccessState } from './core/mobile-create';
import { MobilePipelineAddEntry } from './views/mobile/pipeline-add-entry';
import { PipelineAddEntryButton } from './views/pipeline-add-entry';

/**
 * Generic pipeline entry creation: a toolbar button on desktop, and the
 * floating `+ Entry` pill on touch with allowed CRM access (suppressing while
 * access is pending/errored and keeping the toolbar button for denied members
 * on a shared pipeline).
 */
export function PipelineAddEntry(props: {
  canEdit: boolean;
  accessState: CrmAccessState;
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
        accessState={props.accessState}
        onCreate={props.onCreate}
      />
    </Show>
  );
}
