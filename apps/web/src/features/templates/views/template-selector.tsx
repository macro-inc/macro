import type { ComponentProps } from 'solid-js';
import { TemplateDropdown } from '../components/template-picker';

export function DesktopTemplateSelector(
  props: ComponentProps<typeof TemplateDropdown>
) {
  return <TemplateDropdown {...props} />;
}
