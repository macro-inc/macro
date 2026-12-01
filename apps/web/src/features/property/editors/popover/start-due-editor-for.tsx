import {
  type Accessor,
  type Component,
  type ComponentProps,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { DateProperty } from '../../types';
import type { DateField } from '../../utils/start-due';
import { PopoverEditor } from './PopoverEditor';
import { StartDueDateEditor, type StartDueEditorProps } from './StartDueEditor';

/**
 * The editor for a Start Date or Due Date pill, row or cell: that date's own
 * picker while `enabled`, the plain date picker otherwise. Make it once per
 * pill, outside its render, so a save never remounts an open picker.
 */
export function startDueEditorFor(options: {
  field: DateField;
  enabled: Accessor<boolean>;
  other: Accessor<DateProperty | undefined>;
  saveOther: StartDueEditorProps['saveOther'];
  /** In place of `StartDueDateEditor`, for a view that picks by device itself. */
  editor?: Component<StartDueEditorProps>;
  /** The editor while the picker is off; `Property.SheetEditor` in a sheet. */
  fallback?: typeof PopoverEditor;
}) {
  return (props: ComponentProps<typeof PopoverEditor>) => (
    <Show
      when={options.enabled()}
      fallback={
        <Dynamic component={options.fallback ?? PopoverEditor} {...props} />
      }
    >
      <Dynamic
        component={options.editor ?? StartDueDateEditor}
        field={options.field}
        other={options.other}
        saveOther={options.saveOther}
      />
    </Show>
  );
}
