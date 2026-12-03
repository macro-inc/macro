import { Button } from '@ui';
import type { ComponentProps } from 'solid-js';
import {
  type TemplateDropdown,
  TemplatePicker,
} from '../../components/template-picker';

export function MobileTemplateSelector(
  props: ComponentProps<typeof TemplateDropdown>
) {
  return (
    <>
      <Button
        variant="secondary"
        size="sm"
        disabled={props.disabled}
        onClick={() => props.onOpenChange(true)}
      >
        {props.selectedLabel}
      </Button>
      <TemplatePicker {...props} />
    </>
  );
}
