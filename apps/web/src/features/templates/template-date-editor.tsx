import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import type { TemplateDatePillProps } from './components/template-date-pill';
import { MobileTemplateDateEditor } from './views/mobile/template-date-editor';
import { DesktopTemplateDateEditor } from './views/template-date-editor';

/** Date-default editor's single desktop/phone composition boundary. */
export function TemplateDateEditor(props: TemplateDatePillProps) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={<DesktopTemplateDateEditor {...props} />}
    >
      <MobileTemplateDateEditor {...props} />
    </Show>
  );
}
