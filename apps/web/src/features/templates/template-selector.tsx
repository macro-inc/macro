import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { type ComponentProps, Show } from 'solid-js';
import type { TemplateDropdown } from './components/template-picker';
import { MobileTemplateSelector } from './views/mobile/template-selector';
import { DesktopTemplateSelector } from './views/template-selector';

/** One device boundary for the reusable template picker. */
export function TemplateSelector(
  props: ComponentProps<typeof TemplateDropdown>
) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={<DesktopTemplateSelector {...props} />}
    >
      <MobileTemplateSelector {...props} />
    </Show>
  );
}
