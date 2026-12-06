import {
  applyDurationToDate,
  type ParsedDuration,
  parseDurationString,
} from '@core/util/dateSearch/dateParser';
import { searchPresets } from '@core/util/dateSearch/presets';
import { parseNaturalDate } from '@core/util/dateSearch/useDateSearch';
import { TZDate } from '@date-fns/tz';
import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import { fixedTemplateDate, templateDayOffset } from './dates';

const DEFAULT_PRESET_IDS = new Set([
  'today',
  'tomorrow',
  'in-1-week',
  'in-2-weeks',
]);

/** Suggestions store whole calendar-day offsets, never durations or timestamps. */
export function searchTemplateDates(
  query: string,
  anchor: Date,
  timeZone: string
): TemplateDate[] {
  const base = new TZDate(anchor, timeZone);
  const input = query.trim();
  const relative = (date: Date): TemplateDate[] => {
    const days = templateDayOffset(date, base, timeZone);
    return Number.isInteger(days) && Math.abs(days) <= 3660
      ? [{ type: 'relative', days }]
      : [];
  };
  const duration = (value: ParsedDuration | null): TemplateDate[] => {
    if (
      !value ||
      !Number.isInteger(value.value) ||
      Math.abs(value.value) > 3660 ||
      !['d', 'w', 'm', 'y'].includes(value.unit)
    )
      return [];
    return relative(applyDurationToDate(base, value));
  };

  if (!input) {
    return [
      ...searchPresets('')
        .filter((preset) => DEFAULT_PRESET_IDS.has(preset.id))
        .flatMap((preset) => relative(preset.getDate(base))),
      ...duration(parseDurationString('1 month')),
    ];
  }

  // Bare numbers deliberately expose both relative units and a fixed day of this month.
  if (/^-?\d+$/.test(input)) {
    const count = Number(input);
    if (count === 0) return [{ type: 'relative', days: 0 }];
    const choices = [
      ...duration({ value: count, unit: 'd' }),
      ...duration({ value: count, unit: 'w' }),
    ];
    if (count >= 1 && count <= 31) {
      const label = `${base.getFullYear()}-${String(base.getMonth() + 1).padStart(2, '0')}-${String(count).padStart(2, '0')}`;
      const date = parseNaturalDate(label, base);
      const fixed = date && fixedTemplateDate(date, timeZone);
      if (fixed) choices.push(fixed);
    }
    return choices;
  }

  // The shared duration parser accepts positive values; the rule source also permits before-anchor rules.
  const negative = input.startsWith('-');
  const parsed = parseDurationString(negative ? input.slice(1) : input);
  if (parsed)
    return duration({
      ...parsed,
      value: negative ? -parsed.value : parsed.value,
    });

  const presets = searchPresets(input);
  if (presets.length) {
    const unique = new Map<number, TemplateDate>();
    for (const preset of presets) {
      for (const rule of relative(preset.getDate(base))) {
        if (rule.type === 'relative') unique.set(rule.days, rule);
      }
    }
    return [...unique.values()];
  }

  const date = parseNaturalDate(input, base);
  const fixed = date && fixedTemplateDate(date, timeZone);
  return fixed ? [fixed] : [];
}
