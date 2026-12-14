import { inEnglish } from '@app/lib/i18n';
import type { PropertyDefinitionDomain } from '@property/types';
import {
  formatBoolean,
  formatDate,
  formatNumber,
  formatOptionValue,
  UNTRANSLATED_LOCALE,
} from '@property/utils/formatting';
import type { SelectedOption } from '@property/utils/task-status';
import { readStoredDate } from '@property/utils/whole-day';
import { match } from 'ts-pattern';

/** One resolved select option of a stored property value. */
export type SelectOptionEntry = {
  id: string;
  label: string;
  color: string | null;
  /** The option's group and source, so a custom Status shows its category. */
  status: SelectedOption;
};

/** Validated entity references for a host that can resolve their display names. */
export function propertyEntityReferences(
  raw: unknown
): Array<{ id: string; type: string }> | undefined {
  const tagged = asTaggedValue(raw);
  if (tagged?.type !== 'EntityReference' || !Array.isArray(tagged.value))
    return undefined;
  const references: Array<{ id: string; type: string }> = [];
  for (const value of tagged.value) {
    if (
      !value ||
      typeof value !== 'object' ||
      typeof value.entity_id !== 'string' ||
      typeof value.entity_type !== 'string'
    )
      return undefined;
    references.push({ id: value.entity_id, type: value.entity_type });
  }
  return references;
}

/**
 * Resolves a stored SelectOption value into its options (label + tag color),
 * for rendering with the property system's option pills. Returns undefined
 * for non-select values or when no option resolves, so callers fall back to
 * the plain text label path.
 */
export function selectOptionEntries(
  raw: unknown,
  definition: PropertyDefinitionDomain | undefined
): SelectOptionEntry[] | undefined {
  const tagged = asTaggedValue(raw);
  if (
    !tagged ||
    tagged.type !== 'SelectOption' ||
    !Array.isArray(tagged.value)
  ) {
    return undefined;
  }
  const entries = tagged.value
    .filter((id): id is string => typeof id === 'string')
    .flatMap((id) => {
      const option = definition?.options?.find((o) => o.id === id);
      if (!option) return [];
      return [
        {
          id,
          label: inEnglish(() => formatOptionValue(option)),
          color: option.color ?? null,
          status: {
            id,
            group: option.group ?? null,
            source_option_id: option.source_option_id ?? null,
            color: option.color ?? null,
          },
        },
      ];
    });
  return entries.length > 0 ? entries : undefined;
}

/**
 * The stored property payload: properties_types' tagged PropertyValue
 * (`{"type": "SelectOption", "value": ["uuid"]}` …). Arrives as untyped
 * JSON, so parse defensively — an unrecognized shape renders no label
 * rather than garbage.
 */
function asTaggedValue(
  raw: unknown
): { type: string; value: unknown; hasTime: boolean } | undefined {
  if (raw === null || typeof raw !== 'object') return undefined;
  const record = raw as Record<string, unknown>;
  if (typeof record.type !== 'string' || !('value' in record)) return undefined;
  return {
    type: record.type,
    value: record.value,
    hasTime: record.has_time === true,
  };
}

/**
 * Human label for one stored property value, resolved against the
 * property's definition (select-option ids → option names). Returns
 * undefined when the value can't be labeled, so callers can fall back to
 * generic wording instead of showing raw ids.
 */
export function propertyValueLabel(
  raw: unknown,
  definition: PropertyDefinitionDomain | undefined
): string | undefined {
  const tagged = asTaggedValue(raw);
  if (!tagged) return undefined;

  // The activity feed is not translated yet: its values stay in English.
  return inEnglish(() =>
    match(tagged.type)
      .with('String', () =>
        typeof tagged.value === 'string' ? tagged.value : undefined
      )
      .with('Number', () =>
        typeof tagged.value === 'number'
          ? formatNumber(tagged.value)
          : undefined
      )
      .with('Boolean', () =>
        typeof tagged.value === 'boolean'
          ? formatBoolean(tagged.value)
          : undefined
      )
      .with('Date', () =>
        typeof tagged.value === 'string'
          ? formatDate(
              readStoredDate(tagged.value, tagged.hasTime),
              UNTRANSLATED_LOCALE
            )
          : undefined
      )
      .with('SelectOption', () => {
        if (!Array.isArray(tagged.value)) return undefined;
        const labels = tagged.value
          .filter((id): id is string => typeof id === 'string')
          .map((id) => {
            const option = definition?.options?.find((o) => o.id === id);
            return option ? formatOptionValue(option) : undefined;
          })
          .filter((label): label is string => label !== undefined);
        return labels.length > 0 ? labels.join(', ') : undefined;
      })
      .with('Link', () =>
        Array.isArray(tagged.value)
          ? tagged.value.filter((v) => typeof v === 'string').join(', ') ||
            undefined
          : undefined
      )
      .with('EntityReference', () =>
        Array.isArray(tagged.value) && tagged.value.length > 0
          ? tagged.value.length === 1
            ? 'an item'
            : `${tagged.value.length} items`
          : undefined
      )
      .otherwise(() => undefined)
  );
}
