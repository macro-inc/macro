import { UserIcon } from '@core/component/UserIcon';
import ProjectIcon from '@icon/system/regular/cube.svg';
import SourceIcon from '@icon/system/regular/link.svg';
import CalendarIcon from '@phosphor/calendar-blank.svg';
import { PropertyValueIcon } from '@property/component/propertyValue/PropertyValueIcon';
import { cn } from '@ui';
import { type JSX, Show } from 'solid-js';
import { AgentGlyph } from '../agent-field/AgentGlyph';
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
 * - ENTITY+USER: avatar for the first user; the Agent's glyph (`AgentGlyph`).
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
    return (
      <Show when={optionId()}>
        {(id) => <PropertyValueIcon optionId={id()} class={props.class} />}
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
    if (props.property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT) {
      return (
        <Show when={userId()}>
          {(id) => <AgentGlyph id={id()} class={props.class} />}
        </Show>
      );
    }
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
