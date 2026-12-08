import type { BadgeSize, BadgeVariant } from '@ui';
import { splitProps } from 'solid-js';
import { useProperty } from '../core/context';
import { hasValue } from '../utils/typeGuards';
import {
  PropertyEditTrigger,
  type PropertyEditTriggerProps,
} from './PropertyEditTrigger';
import { propertyPillClasses } from './property-pill-classes';

export type PropertyPillProps = PropertyEditTriggerProps & {
  variant?: BadgeVariant;
  size?: BadgeSize;
  /** Styles the pill empty when it shows only part of the value. */
  empty?: boolean;
};

/**
 * Canonical property-editor pill. It owns editability-aware interaction
 * styles while leaving property-specific icon, text, and caret composition to
 * its caller.
 */
export function PropertyPill(props: PropertyPillProps) {
  const ctx = useProperty();
  const [local, rest] = splitProps(props, [
    'variant',
    'size',
    'class',
    'empty',
  ]);
  const isReadOnly = () => !ctx.canEdit() || ctx.property().isMetadata;
  const isEmpty = () => local.empty ?? !hasValue(ctx.property());

  const classes = () =>
    propertyPillClasses({
      variant: local.variant,
      size: local.size,
      class: local.class,
      readOnly: isReadOnly(),
      empty: isEmpty(),
    });

  return (
    <PropertyEditTrigger
      data-slot="property-pill"
      data-readonly={isReadOnly() ? '' : undefined}
      aria-disabled={isReadOnly()}
      class={classes()}
      {...rest}
    />
  );
}
