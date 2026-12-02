import { formatLocale, t } from '@app/lib/i18n';
import type { TemplateDate } from '@service-storage/generated/schemas/templateDate';
import { type Accessor, createMemo } from 'solid-js';
import { searchTemplateDates } from '../core/date-search';
import { resolveTemplateDates } from '../core/dates';

export type TemplateDateAnchor = 'today' | 'start';

export function templateDateResolvedLabel(
  rule: TemplateDate,
  anchor: Date,
  timeZone: string
): string {
  const date = resolveTemplateDates(
    { start: rule, due: null },
    anchor,
    timeZone
  ).start;
  return date
    ? new Intl.DateTimeFormat(formatLocale(), {
        month: 'short',
        day: 'numeric',
        timeZone,
      }).format(date)
    : '';
}

/** Relative labels describe saved rules; the secondary label is only today's resolved preview. */
export function templateDateRuleLabel(
  rule: TemplateDate,
  anchor: TemplateDateAnchor,
  timeZone: string
): string {
  if (rule.type === 'fixed')
    return templateDateResolvedLabel(rule, new Date(), timeZone);
  if (rule.days === 0)
    return t(
      anchor === 'start'
        ? 'create.templateSameDayAsStart'
        : 'create.templateSameDayAsUse'
    );
  const weeks = rule.days % 7 === 0;
  const count = Math.abs(weeks ? rule.days / 7 : rule.days);
  if (anchor === 'start') {
    if (weeks)
      return t(
        rule.days < 0
          ? 'create.templateWeeksBeforeStart'
          : 'create.templateWeeksAfterStart',
        { count }
      );
    return t(
      rule.days < 0
        ? 'create.templateDaysBeforeStart'
        : 'create.templateDaysAfterStartRule',
      { count }
    );
  }
  if (weeks)
    return t(
      rule.days < 0
        ? 'create.templateWeeksBeforeToday'
        : 'create.templateWeeksAfterToday',
      { count }
    );
  return t(
    rule.days < 0
      ? 'create.templateDaysBeforeToday'
      : 'create.templateDaysAfterTodayRule',
    { count }
  );
}

export function templateDateCompactLabel(
  rule: TemplateDate,
  anchor: TemplateDateAnchor
): string {
  if (rule.type !== 'relative') return '';
  const weeks = rule.days !== 0 && rule.days % 7 === 0;
  const count = Math.abs(weeks ? rule.days / 7 : rule.days);
  if (anchor === 'start') {
    if (weeks)
      return t(
        rule.days < 0
          ? 'create.templateStartMinusWeeks'
          : 'create.templateStartPlusWeeks',
        { count }
      );
    return t(
      rule.days < 0
        ? 'create.templateStartMinusDays'
        : 'create.templateStartPlusDays',
      { count }
    );
  }
  if (rule.days === 0) return t('create.templateSameDay');
  if (rule.days === 1) return t('create.templateDayAfter');
  if (rule.days === -1) return t('create.templateDayBefore');
  if (weeks)
    return t(
      rule.days < 0
        ? 'create.templateBeforeWeeks'
        : 'create.templateAfterWeeks',
      { count }
    );
  return t(
    rule.days < 0 ? 'create.templateBeforeDays' : 'create.templateAfterDays',
    { count }
  );
}

export function createTemplateDateSearch(options: {
  query: Accessor<string>;
  anchor: Accessor<Date>;
  anchorKind: Accessor<TemplateDateAnchor>;
  timeZone: string;
}) {
  return createMemo(() =>
    searchTemplateDates(
      options.query(),
      options.anchor(),
      options.timeZone
    ).map((value) => ({
      value,
      displayText:
        value.type === 'relative' && options.anchorKind() === 'today'
          ? templateDateCompactLabel(value, 'today')
          : templateDateRuleLabel(
              value,
              options.anchorKind(),
              options.timeZone
            ),
      group:
        value.type === 'fixed'
          ? t('create.templateFixedDate')
          : t(
              options.anchorKind() === 'start'
                ? 'create.templateRelativeToStart'
                : 'create.templateRelativeToUseDay'
            ),
      secondaryText:
        value.type === 'fixed'
          ? t('create.templateFixedDate')
          : templateDateResolvedLabel(
              value,
              options.anchor(),
              options.timeZone
            ),
    }))
  );
}
