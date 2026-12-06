import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import type { DatabaseMentionPickerProps } from '../database/components/grid-cell';
import { DatabaseProjectPicker as DesktopProjectPicker } from './views/database-project-picker';
import { MobileDatabaseProjectPicker } from './views/mobile/database-project-picker';

/** A Projects cell's picker: a popover at the cell, or a picker sheet on touch. */
export function DatabaseProjectPicker(props: DatabaseMentionPickerProps) {
  return (
    <Show when={isTouchDevice()} fallback={<DesktopProjectPicker {...props} />}>
      <MobileDatabaseProjectPicker {...props} />
    </Show>
  );
}
