import { cn } from '@ui';
import type { Property } from '../types';
import { propertyDisplayName } from '../utils/system-labels';

type Props = {
  property: Property;
  class?: string;
};

/**
 * Renders the property's display name — no styling beyond truncate.
 */
export function PropertyLabel(props: Props) {
  return (
    <span class={cn('truncate', props.class)}>
      {propertyDisplayName(props.property)}
    </span>
  );
}
