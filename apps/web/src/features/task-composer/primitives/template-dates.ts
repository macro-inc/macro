import { fixedTemplateDate } from '@app/features/templates/core/dates';
import type { TemplateDateSnapshot } from '@app/features/templates/primitives/date-defaults';
import { createTemplateDateDefaults } from '@app/features/templates/primitives/date-defaults';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyApiValues } from '@property/types';
import { dateFieldOf } from '@property/utils/start-due';

/** Adapts the shared date-rule state to task property values. */
export function createTaskTemplateDates(options: {
  values: Record<string, PropertyApiValues>;
  write(id: string, value: PropertyApiValues): void;
  initial?: TemplateDateSnapshot;
  protectedIds?(): ReadonlySet<string>;
}) {
  const id = {
    start: SYSTEM_PROPERTY_IDS.START_DATE,
    due: SYSTEM_PROPERTY_IDS.DUE_DATE,
  };
  const date = (propertyId: string) => {
    const value = options.values[propertyId];
    return value?.valueType === 'DATE' && value.value
      ? new Date(value.value)
      : null;
  };
  const defaults = createTemplateDateDefaults({
    initial: options.initial,
    timeZone: () => Intl.DateTimeFormat().resolvedOptions().timeZone,
    read: () => ({ start: date(id.start), due: date(id.due) }),
    write: (field, value) =>
      options.write(id[field], { valueType: 'DATE', value }),
  });
  const write = (propertyId: string, value: PropertyApiValues) => {
    const field = dateFieldOf(propertyId);
    if (field && value.valueType === 'DATE' && defaults.dates()) {
      defaults.setAbsolute(field, value.value ? new Date(value.value) : null);
    }
    // Keep the ordinary date editor's exact instant and optional time precision.
    options.write(propertyId, value);
  };
  const apply: typeof defaults.apply = (rules, appliedAt) => {
    if (!rules) return defaults.apply(rules, appliedAt);
    const protectedIds = options.protectedIds?.();
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    defaults.apply(
      {
        ...rules,
        ...(protectedIds?.has(id.start)
          ? { start: fixedTemplateDate(date(id.start), zone) }
          : {}),
        ...(protectedIds?.has(id.due)
          ? { due: fixedTemplateDate(date(id.due), zone) }
          : {}),
      },
      appliedAt
    );
  };
  return { ...defaults, apply, write };
}
