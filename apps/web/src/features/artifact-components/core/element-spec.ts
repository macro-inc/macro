import type { PropertySpecs } from './properties';

/**
 * An element's public HTML contract: its tag, attributes and properties,
 * slots and events. The element is built from it and the catalog agents read
 * is generated from it, so the two cannot disagree.
 */
export type ElementSpec<Specs extends PropertySpecs = PropertySpecs> = {
  tag: `macro-${string}`;
  /** The app component it renders. */
  component: string;
  summary: string;
  properties: Specs;
  /** Slot name (`''` for the default slot) to what goes there. */
  slots?: Record<string, string>;
  /** Event type to when it fires and what `detail` holds. */
  events?: Record<string, string>;
  /** Method name to what it does. */
  methods?: Record<string, string>;
  /** Takes part in a `<form>` under its `name`. */
  formAssociated?: boolean;
  /** A short HTML usage example. */
  example: string;
};

export function elementSpec<const Specs extends PropertySpecs>(
  spec: ElementSpec<Specs>
): ElementSpec<Specs> {
  return spec;
}
