import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { useProperty } from '@property/core/context';
import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import { createSignal, Show } from 'solid-js';
import type { TemplateDatePillProps } from '../../components/template-date-pill';
import { fixedTemplateDate } from '../../core/dates';
import { TemplateDateEditorBody } from '../shared/template-date-editor-body';

export function MobileTemplateDateEditor(props: TemplateDatePillProps) {
  const context = useProperty();
  return (
    <Show when={context.editorOpen()}>
      <TemplateDateSession {...props} />
    </Show>
  );
}

/** A sheet owns its tentative rule until Done; closing or cancelling leaves defaults intact. */
function TemplateDateSession(props: TemplateDatePillProps) {
  const context = useProperty();
  const initial = props.defaults.dates()?.[props.field];
  const [rule, setRule] = createSignal<TemplateDate | null>(
    initial === undefined
      ? fixedTemplateDate(
          props.property.value ? new Date(props.property.value) : null,
          Intl.DateTimeFormat().resolvedOptions().timeZone
        )
      : initial
  );
  let edited = false;
  return (
    <PickerSheet.Root
      open={context.editorOpen()}
      onCancel={context.closeEditor}
      focusSearch={false}
    >
      <PickerSheet.Header
        title={props.property.displayName}
        onDone={() => {
          if (edited) props.defaults.setRule(props.field, rule());
          context.closeEditor();
        }}
      />
      <PickerSheet.Body>
        <TemplateDateEditorBody
          {...props}
          fillHeight
          selection={{
            get rule() {
              return rule();
            },
            onChange: (value) => {
              edited = true;
              setRule(value);
            },
          }}
        />
      </PickerSheet.Body>
    </PickerSheet.Root>
  );
}
