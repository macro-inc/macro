import { t } from '@app/lib/i18n';
import { CommandMenuEmptyState } from '@ui';
import { Show } from 'solid-js';
import { PickerRowsSkeleton } from '../editors/picker-skeleton';

/** Whether the values a saved item already holds have been read. */
export type SavedValueState = 'known' | 'loading' | 'failed';

/** Takes the place of an editor's rows until the item's values are read. */
export function SavedValueStatus(props: {
  state: SavedValueState;
  valuesLabel: string;
}) {
  return (
    <Show
      when={props.state === 'failed'}
      fallback={
        <PickerRowsSkeleton
          label={t('entityActions.propertyValuesLoading', {
            values: props.valuesLabel,
          })}
          count={3}
        />
      }
    >
      <CommandMenuEmptyState>
        {t('entityActions.propertyValuesUnavailable', {
          values: props.valuesLabel,
        })}
      </CommandMenuEmptyState>
    </Show>
  );
}
