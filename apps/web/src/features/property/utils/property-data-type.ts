import type { DataType } from '@service-properties/generated/schemas/dataType';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { PropertyDataType } from '@service-properties/generated/schemas/propertyDataType';
import { match } from 'ts-pattern';
import type { PropertyDefinitionDomain } from '../types';
import { getPropertyDataTypeDropdownOptions } from './display';
import { parseEntityType } from './entityConversion';

/** One of the types a new property can have, as the type pickers list them. */
export type PropertyTypeValue = ReturnType<
  typeof getPropertyDataTypeDropdownOptions
>[number]['value'];

type BaseType =
  | 'string'
  | 'number'
  | 'boolean'
  | 'date'
  | 'date_range'
  | 'entity'
  | 'select_number'
  | 'select_string'
  | 'link';

export function parsePropertyTypeValue(value: PropertyTypeValue): {
  type: BaseType;
  specificType?: EntityType | null;
} {
  if (value.startsWith('entity:')) {
    return {
      type: 'entity',
      specificType: parseEntityType(value.split(':')[1]) ?? null,
    };
  }
  if (value === 'entity') return { type: 'entity', specificType: null };
  return { type: value as Exclude<BaseType, 'entity'> };
}

/** The shape `PropertyDataTypeIcon` reads, so a type shows its usual icon. */
export function propertyTypeIconProperty(
  value: PropertyTypeValue
): Pick<PropertyDefinitionDomain, 'valueType' | 'specificEntityType'> {
  const { type, specificType } = parsePropertyTypeValue(value);
  return {
    valueType: (type === 'entity' ? 'ENTITY' : type.toUpperCase()) as DataType,
    specificEntityType: specificType ?? null,
  };
}

/** Option types need at least one option before they can be created. */
export function propertyTypeTakesOptions(value: PropertyTypeValue): boolean {
  const { type } = parsePropertyTypeValue(value);
  return type === 'select_string' || type === 'select_number';
}

/** Types that hold one value or several. */
export function propertyTypeTakesMulti(value: PropertyTypeValue): boolean {
  const { type } = parsePropertyTypeValue(value);
  return (
    type === 'select_string' ||
    type === 'select_number' ||
    type === 'entity' ||
    type === 'link'
  );
}

/** Trimmed, non-empty option values in order, each kept once. */
export function uniqueOptionValues(values: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of values) {
    const value = raw.trim();
    if (!value || seen.has(value)) continue;
    seen.add(value);
    out.push(value);
  }
  return out;
}

/** Whether some non-empty option value appears more than once. */
export function hasDuplicateOptionValues(values: readonly string[]): boolean {
  const filled = values.map((value) => value.trim()).filter(Boolean);
  return new Set(filled).size !== filled.length;
}

/**
 * The data type a create request sends. Option values arrive as typed; empty
 * ones are dropped, repeats kept once, and number options that don't parse
 * are dropped.
 */
export function buildPropertyDataType(
  value: PropertyTypeValue,
  options: { multi: boolean; optionValues?: readonly string[] }
): PropertyDataType {
  const { type, specificType } = parsePropertyTypeValue(value);
  const optionValues = uniqueOptionValues(options.optionValues ?? []);
  return match(type)
    .with('string', 'number', 'boolean', 'date', 'date_range', (simple) => ({
      type: simple,
    }))
    .with('link', () => ({ type: 'link' as const, multi: options.multi }))
    .with('select_string', () => ({
      type: 'select_string' as const,
      multi: options.multi,
      options: optionValues.map((option, index) => ({
        value: option,
        display_order: index,
      })),
    }))
    .with('select_number', () => {
      const numbers = [
        ...new Set(
          optionValues.map(Number).filter((number) => !Number.isNaN(number))
        ),
      ];
      return {
        type: 'select_number' as const,
        multi: options.multi,
        options: numbers.map((option, index) => ({
          value: option,
          display_order: index,
        })),
      };
    })
    .with('entity', () => ({
      type: 'entity' as const,
      multi: options.multi,
      specific_type: specificType,
    }))
    .exhaustive();
}

/**
 * A definition's type as the type pickers name it ("Text", "Option", "User"),
 * without the single or multi qualifier.
 */
export function propertyTypeLabel(
  definition: Pick<PropertyDefinitionDomain, 'valueType' | 'specificEntityType'>
): string {
  const options = getPropertyDataTypeDropdownOptions();
  const value =
    definition.valueType === 'ENTITY'
      ? definition.specificEntityType
        ? `entity:${definition.specificEntityType}`
        : 'entity'
      : definition.valueType.toLowerCase();
  const option = options.find((candidate) => candidate.value === value);
  if (option) return option.label;
  if (definition.valueType === 'ENTITY' && definition.specificEntityType) {
    const name = definition.specificEntityType.toLowerCase();
    return name.charAt(0).toUpperCase() + name.slice(1);
  }
  const name = definition.valueType.toLowerCase().replace(/_/g, ' ');
  return name.charAt(0).toUpperCase() + name.slice(1);
}
