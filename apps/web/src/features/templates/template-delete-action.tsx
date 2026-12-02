import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { MobileTemplateDeleteAction } from './views/mobile/template-delete-action';
import { TemplateDeleteActionView } from './views/template-delete-action';

export type TemplateDeleteActionProps = { disabled: boolean; onDelete(): void };

/** One device boundary keeps both template editors on the same header action. */
export function TemplateDeleteAction(props: TemplateDeleteActionProps) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={<TemplateDeleteActionView {...props} />}
    >
      <MobileTemplateDeleteAction {...props} />
    </Show>
  );
}
