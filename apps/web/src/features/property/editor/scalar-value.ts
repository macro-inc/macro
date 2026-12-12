import { t } from '@app/lib/i18n';
import { NUMBER_DECIMAL_PLACES } from '../constants';
import type {
  Property,
  PropertyApiValues,
  PropertyDefinitionDomain,
} from '../types';

export type ScalarPropertyValueType = 'STRING' | 'NUMBER' | 'BOOLEAN';
export type ScalarInputPropertyValueType = 'STRING' | 'NUMBER';

const FINITE_NUMBER_PATTERN = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;
const PARTIAL_NUMBER_PREFIX_PATTERN = /^[+-]?\.?$/;

export function isScalarPropertyType(
  valueType:
    | Property['valueType']
    | PropertyDefinitionDomain['valueType']
    | undefined
): valueType is ScalarPropertyValueType {
  return (
    valueType === 'STRING' || valueType === 'NUMBER' || valueType === 'BOOLEAN'
  );
}

/**
 * Parses a finite number for a NUMBER property and rounds to the shared
 * decimal precision. Rejects trailing junk (e.g. "12px"), hex, and non-finite inputs.
 */
export function parseScalarNumber(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed || !FINITE_NUMBER_PATTERN.test(trimmed)) return null;

  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed)) return null;

  const rounded = parseFloat(parsed.toFixed(NUMBER_DECIMAL_PLACES));
  return Object.is(rounded, -0) ? 0 : rounded;
}

export function getExistingTextOrNumberValue(
  property: Property | PropertyDefinitionDomain | undefined
): string | number | null {
  if (!property || !('value' in property)) return null;
  if (property.valueType === 'STRING') {
    return typeof property.value === 'string' && property.value.length > 0
      ? property.value
      : null;
  }
  if (property.valueType === 'NUMBER') {
    return typeof property.value === 'number' && Number.isFinite(property.value)
      ? property.value
      : null;
  }
  return null;
}

export function getExistingBooleanValue(
  property: Property | PropertyDefinitionDomain | undefined
): boolean | null {
  if (!property || !('value' in property)) return null;
  if (property.valueType !== 'BOOLEAN') return null;
  return typeof property.value === 'boolean' ? property.value : null;
}

export type ScalarSubmitResolution =
  | { kind: 'save'; apiValue: PropertyApiValues }
  | { kind: 'clear'; apiValue: PropertyApiValues }
  | { kind: 'incomplete'; message: string }
  | { kind: 'invalid'; message: string }
  | { kind: 'empty' };

/**
 * Resolves what submitting the current text/number draft should do:
 * - Non-empty valid input saves the value.
 * - Empty input when an existing value is set clears it to `null`.
 * - Empty input with no existing value is a no-op (`empty`).
 * - In-progress sign/decimal prefixes (`-`, `+`, `.`, `-.`, `+.`) disable save
 *   as `incomplete` without flashing an immediate error while typing.
 * - Malformed number input returns `invalid` with a validation message.
 */
export function resolveScalarSubmit(options: {
  valueType: ScalarInputPropertyValueType;
  rawValue: string;
  hasExistingValue: boolean;
}): ScalarSubmitResolution {
  const trimmed = options.rawValue.trim();

  if (!trimmed) {
    if (!options.hasExistingValue) return { kind: 'empty' };
    return {
      kind: 'clear',
      apiValue: { valueType: options.valueType, value: null },
    };
  }

  if (options.valueType === 'NUMBER') {
    if (PARTIAL_NUMBER_PREFIX_PATTERN.test(trimmed)) {
      return {
        kind: 'incomplete',
        message: t('taskProperties.enterValidNumber'),
      };
    }
    const parsed = parseScalarNumber(trimmed);
    if (parsed === null) {
      return { kind: 'invalid', message: t('taskProperties.enterValidNumber') };
    }
    return {
      kind: 'save',
      apiValue: { valueType: 'NUMBER', value: parsed },
    };
  }

  return {
    kind: 'save',
    apiValue: { valueType: 'STRING', value: trimmed },
  };
}
