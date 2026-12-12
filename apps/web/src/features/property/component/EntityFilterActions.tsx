import { t } from '@app/lib/i18n';
import FilterIcon from '@icon/system/regular/funnel-simple.svg';
import type { EntityReference } from '@service-properties/generated/schemas/entityReference';
import { For, Show } from 'solid-js';
import { usePropertyEntityDisplay } from '../hooks/usePropertyEntityDisplay';
import type { Property } from '../types';
import { getEntityValues } from '../utils/typeGuards';
import { EntityDisplayName } from './EntityDisplayName';
import { NamedPhrase } from './NamedPhrase';

/** A hover card's "Filter by <name>" row for each person or project a property holds, as tag chips offer for their tag. */
export function EntityFilterActions(props: {
  property: Property;
  onFilter: (entityId: string) => void;
}) {
  const entities = () =>
    props.property.valueType === 'ENTITY' &&
    (props.property.specificEntityType === 'USER' ||
      props.property.specificEntityType === 'INITIATIVE')
      ? getEntityValues(props.property)
      : [];

  return (
    <Show when={entities().length > 0}>
      <div class="flex flex-col gap-0.5 text-ink">
        <For each={entities()}>
          {(entity) => (
            <EntityFilterAction entity={entity} onFilter={props.onFilter} />
          )}
        </For>
      </div>
    </Show>
  );
}

function EntityFilterAction(props: {
  entity: EntityReference;
  onFilter: (entityId: string) => void;
}) {
  const entity = usePropertyEntityDisplay(
    () => props.entity.entity_id,
    () => props.entity.entity_type
  );

  return (
    <button
      type="button"
      class="flex w-full min-w-0 items-center gap-2 whitespace-nowrap rounded-md px-2 py-1.5 text-left hover:bg-hover"
      onClick={(event) => {
        event.stopPropagation();
        props.onFilter(props.entity.entity_id);
      }}
    >
      <FilterIcon class="size-3.5 shrink-0 text-ink-muted" />
      <span class="min-w-0 max-w-[30ch] truncate">
        <NamedPhrase
          phrase={(name) => t('taskProperties.filterByNamed', { name })}
          name={
            <EntityDisplayName
              name={entity.name()}
              loading={entity.isLoading()}
              class="font-medium"
            />
          }
        />
      </span>
    </button>
  );
}
