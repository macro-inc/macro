import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { useProperty } from '@property/core/context';
import { Show } from 'solid-js';
import type { TemplateDatePillProps } from '../../components/template-date-pill';
import { TemplateDateEditorBody } from '../shared/template-date-editor-body';

export function MobileTemplateDateEditor(props: TemplateDatePillProps) {
  const context = useProperty();
  return (
    <Show when={context.editorOpen()}>
      <PickerSheet.Root
        open={context.editorOpen()}
        onCancel={context.closeEditor}
      >
        <PickerSheet.Header
          title={props.property.displayName}
          onDone={context.closeEditor}
        />
        <PickerSheet.Body>
          <TemplateDateEditorBody {...props} />
        </PickerSheet.Body>
      </PickerSheet.Root>
    </Show>
  );
}
