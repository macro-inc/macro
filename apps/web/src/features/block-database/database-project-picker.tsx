import { t } from '@app/lib/i18n';
import { PickerSheet } from '@components/app/mobile/PickerSheet';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { PropertyEntitySelector } from '@property/editors/selectors/PropertyEntitySelector';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { Dropdown } from '@ui/components/Dropdown';
import { Show, Suspense } from 'solid-js';
import type { DatabaseMentionPickerProps } from '../database/components/grid-cell';

/**
 * A Projects cell's picker: the task Project field's own selector, in a
 * popover at the cell or, on touch, a picker sheet. Picking applies at once,
 * as a single choice does in the Project field; picking the current project
 * again keeps it, and Delete on the cell clears it.
 */
export function DatabaseProjectPicker(props: DatabaseMentionPickerProps) {
  const pick = (
    ids: Set<string>,
    picked?: { id: string; entity_type: EntityType; name: string }[]
  ) => {
    const id = ids.values().next().value;
    if (!id) return;
    const name = picked?.find((entity) => entity.id === id)?.name;
    props.onSelect({ id, entityType: 'INITIATIVE', label: name || id });
  };
  const selector = (fillHeight: boolean) => (
    <Suspense
      fallback={
        <div class="px-3 py-4 text-sm text-ink-muted">
          {t('common.loading')}
        </div>
      }
    >
      <PropertyEntitySelector
        config={{
          isMultiSelect: false,
          placeholder: t('viewMenus.searchProjects'),
          specificEntityType: 'INITIATIVE',
          initialSearch: props.search,
          fillHeight,
        }}
        selectedOptions={() => new Set(props.value ? [props.value] : [])}
        setSelectedOptions={pick}
        onClose={() => props.onClose()}
        onCancel={() => props.onClose()}
      />
    </Suspense>
  );
  return (
    <Show
      when={isTouchDevice()}
      fallback={
        <Dropdown
          open
          onOpenChange={(open) => {
            if (!open) props.onClose();
          }}
          getAnchorRect={() => props.anchor?.getBoundingClientRect()}
          placement="bottom-start"
          fitViewport
        >
          <EditorPopover onClose={() => props.onClose()} mount={props.mount}>
            {selector(false)}
          </EditorPopover>
        </Dropdown>
      }
    >
      <PickerSheet.Root open onCancel={() => props.onClose()}>
        <PickerSheet.Header
          title={t('viewMenus.project')}
          onDone={() => props.onClose()}
        />
        <PickerSheet.Body>{selector(true)}</PickerSheet.Body>
      </PickerSheet.Root>
    </Show>
  );
}
