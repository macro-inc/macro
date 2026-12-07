/**
 * The kinds of value an element property holds, and how each is read from its
 * HTML attribute. Attributes are the HTML spelling (`full-width`); properties
 * are the JavaScript one (`fullWidth`).
 */
export type PropertyKind = 'string' | 'boolean' | 'number' | 'json';

export type PropertySpec = {
  kind: PropertyKind;
  /** What it does, for the catalog. */
  description: string;
  /** A string property that takes one of these values; others read as
   * unset. */
  values?: readonly string[];
  /** Written back to the attribute when the element changes it itself (a
   * person opening a dialog or picking a value). */
  reflect?: boolean;
  /** Property only: no attribute (lists and objects set from script). */
  propertyOnly?: boolean;
};

export type PropertySpecs = Record<string, PropertySpec>;

type StringValue<Spec extends PropertySpec> =
  Spec['values'] extends readonly (infer Value)[] ? Value : string;

export type PropertyValue<Spec extends PropertySpec> =
  Spec['kind'] extends 'boolean'
    ? boolean
    : Spec['kind'] extends 'number'
      ? number | undefined
      : Spec['kind'] extends 'string'
        ? StringValue<Spec> | undefined
        : unknown;

export type PropertyValues<Specs extends PropertySpecs> = {
  [Name in keyof Specs]: PropertyValue<Specs[Name]>;
};

/** `fullWidth` → `full-width`. */
export function attributeName(property: string): string {
  return property.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
}

/** The property's value for an attribute value (`null` when absent). */
export function parseAttribute(spec: PropertySpec, value: string | null) {
  if (spec.kind === 'boolean') return value !== null && value !== 'false';
  if (value === null) return undefined;
  if (spec.kind === 'string') return normalize(spec, value);
  if (spec.kind === 'number') {
    const number = Number(value);
    return value.trim() === '' || Number.isNaN(number) ? undefined : number;
  }
  return parseJson(value);
}

/** A value set as a property, held as its declared kind. */
export function normalize(spec: PropertySpec, value: unknown): unknown {
  if (spec.kind === 'boolean') return !!value;
  if (value === undefined || value === null) return undefined;
  if (spec.kind === 'number') {
    const number = Number(value);
    return Number.isNaN(number) ? undefined : number;
  }
  if (spec.kind === 'string') {
    const text = String(value);
    if (spec.values && !spec.values.includes(text)) return undefined;
    return text;
  }
  return value;
}

function parseJson(value: string): unknown {
  try {
    return JSON.parse(value);
  } catch {
    return undefined;
  }
}

/** The attribute value for a property value; `null` removes it. */
export function formatAttribute(
  kind: PropertyKind,
  value: unknown
): string | null {
  if (kind === 'boolean') return value ? '' : null;
  if (value === undefined || value === null) return null;
  if (kind === 'json') return JSON.stringify(value);
  return String(value);
}
