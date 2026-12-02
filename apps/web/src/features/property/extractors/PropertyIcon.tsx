import { TaskStatusIcon } from '@core/component/TaskStatusIcon';
import { UserIcon } from '@core/component/UserIcon';
import ProjectIcon from '@icon/system/regular/cube.svg';
import SourceIcon from '@icon/system/regular/link.svg';
import CalendarIcon from '@phosphor/calendar-blank.svg';
import { PropertyValueIcon } from '@property/component/propertyValue/PropertyValueIcon';
import { cn } from '@ui';
import { type JSX, Show } from 'solid-js';
import { SYSTEM_PROPERTY_IDS } from '../identifiers';
import type { Property } from '../types';
import { getEntityValues, getSelectValues } from '../utils';

type Props = {
  property: Property;
  class?: string;
};

/**
 * Renders the icon associated with a property's value:
 * - SELECT_*: option icon for the first value (status/priority icons).
 * - ENTITY+USER: avatar for the first user.
 * - Source: link icon.
 * - ENTITY+INITIATIVE: project icon when the property has a value.
 * - DATE: calendar icon.
 * - everything else: null (extractor stays uninvolved).
 *
 * Uses compact defaults; callers can override sizing and spacing.
 */
export function PropertyIcon(props: Props): JSX.Element {
  if (props.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.SOURCE) {
    return <SourceIcon class={cn('size-3 shrink-0', props.class)} />;
  }
  if (props.property.valueType === 'DATE') {
    return <CalendarIcon class={cn('size-3 shrink-0', props.class)} />;
  }
  if (
    props.property.valueType === 'SELECT_STRING' ||
    props.property.valueType === 'SELECT_NUMBER'
  ) {
    const optionId = () => getSelectValues(props.property)[0];
    if (props.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS) {
      const metadata = () => {
        const status = props.property.options?.find(
          (option) => option.id === optionId()
        )?.status_metadata;
        return status?.id === optionId() ? status : undefined;
      };
      return (
        <Show when={optionId()}>
          {(id) => (
            <TaskStatusIcon
              decorative
              statusId={id()}
              category={metadata()?.category}
              hidden={
                metadata()?.statusVisible === false ||
                metadata()?.categoryVisible === false
              }
              class={props.class}
            />
          )}
        </Show>
      );
    }
    return (
      <Show when={optionId()}>
        {(id) => (
          <PropertyValueIcon
            optionId={id()}
            statusMetadata={
              props.property.options?.find((option) => option.id === id())
                ?.status_metadata ?? undefined
            }
            class={props.class}
          />
        )}
      </Show>
    );
  }

  if (
    props.property.valueType === 'ENTITY' &&
    props.property.specificEntityType === 'INITIATIVE'
  ) {
    return (
      <Show when={getEntityValues(props.property).length > 0}>
        <ProjectIcon class={cn('size-4 shrink-0', props.class)} />
      </Show>
    );
  }

  if (
    props.property.valueType === 'ENTITY' &&
    props.property.specificEntityType === 'USER'
  ) {
    const userId = () => getEntityValues(props.property)[0]?.entity_id;
    return (
      <Show when={userId()}>
        {(id) => (
          <UserIcon
            id={id()}
            size="sm"
            suppressClick
            showTooltip={false}
            class={cn(props.class)}
          />
        )}
      </Show>
    );
  }

  return null;
}
