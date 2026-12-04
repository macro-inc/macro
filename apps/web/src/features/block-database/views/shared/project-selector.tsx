import { t } from '@app/lib/i18n';
import { PropertyEntitySelector } from '@property/editors/selectors/PropertyEntitySelector';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import { Suspense } from 'solid-js';
import type { DatabaseMentionPickerProps } from '../../../database/components/grid-cell';

/**
 * The task Project field's own selector over a Projects cell. Picking applies
 * at once, as a single choice does in the Project field; picking the current
 * project again keeps it, and Delete on the cell clears it.
 */
export function ProjectSelector(
  props: DatabaseMentionPickerProps & { fillHeight: boolean }
) {
  const pick = (
    ids: Set<string>,
    picked?: { id: string; entity_type: EntityType; name: string }[]
  ) => {
    const id = ids.values().next().value;
    if (!id) return;
    const name = picked?.find((entity) => entity.id === id)?.name;
    props.onSelect({ id, entityType: 'INITIATIVE', label: name || id });
  };
  return (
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
          fillHeight: props.fillHeight,
        }}
        selectedOptions={() => new Set(props.value ? [props.value] : [])}
        setSelectedOptions={pick}
        onClose={() => props.onClose()}
        onCancel={() => props.onClose()}
      />
    </Suspense>
  );
}
