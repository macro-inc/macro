import { formatLocale, t } from '@app/lib/i18n';
import { modelLabel } from '@core/component/AI/constant/model-label';
import type { UsageTotals } from '@service-scheduled-action/generated/schemas';
import { match } from 'ts-pattern';
import {
  formatTokens,
  type StepLabel,
  tokensIn,
  totalTokens,
  type UsageUnit,
  usageText,
} from '../core/usage';

/** What `totals` spent, short: "6.4%", or "44.3k" tokens. */
export function usageShort(totals: UsageTotals, unit: UsageUnit): string {
  return usageText(totals, unit, formatLocale());
}

/** What `totals` spent, said in full: "6.4% of allowance", "44.3k tokens". */
export function usageLong(totals: UsageTotals, unit: UsageUnit): string {
  const amount = usageShort(totals, unit);
  return unit.kind === 'allowance'
    ? t('routineUsage.ofAllowance', { amount })
    : t('routineUsage.tokens', { amount });
}

/** "≥6.4%" when `totals` is only the part one read covered. */
export function atLeast(text: string, partial: boolean): string {
  return partial ? t('routineUsage.atLeast', { amount: text }) : text;
}

export function tokens(count: number): string {
  return formatTokens(count, formatLocale());
}

/** Tokens in and out: "1.42M in · 118k out". */
export function tokensInOut(totals: UsageTotals): string {
  return t('routineUsage.modelTokens', {
    tokensIn: tokens(tokensIn(totals)),
    tokensOut: tokens(totals.outputTokens),
  });
}

/** A step's name in usage tables: "1 · Triage the thread". */
export function stepLabelName(label: StepLabel): string {
  return match(label)
    .with({ kind: 'code' }, ({ index, title }) =>
      index < 0
        ? t('routineUsage.stepCode')
        : t('routineUsage.stepNumbered', {
            index: index + 1,
            title: title || t('routineUsage.stepCode'),
          })
    )
    .with({ kind: 'askAi' }, ({ index, title }) =>
      index === undefined
        ? t('routineUsage.stepAskAi')
        : t('routineUsage.stepNumbered', {
            index: index + 1,
            title: title || t('routineUsage.stepAskAi'),
          })
    )
    .with({ kind: 'condition' }, () => t('routineUsage.stepCondition'))
    .with({ kind: 'upgrade' }, () => t('routineUsage.stepUpgrade'))
    .with({ kind: 'created' }, () => t('routineUsage.createdRoutines'))
    .exhaustive();
}

/**
 * What kind of step it is, under its name; undefined when the name says.
 * A code rewrite says its tokens here, since no total or share counts it.
 */
export function stepLabelKind(
  label: StepLabel,
  totals: UsageTotals
): string | undefined {
  return match(label)
    .with({ kind: 'code' }, ({ index }) =>
      index < 0 ? undefined : t('routineUsage.stepCode')
    )
    .with({ kind: 'askAi' }, ({ index }) =>
      index === undefined ? undefined : t('routineUsage.stepAskAi')
    )
    .with({ kind: 'condition' }, () => undefined)
    .with({ kind: 'upgrade' }, () => upgradeNote(totals))
    .with({ kind: 'created' }, ({ routines }) =>
      t('routineUsage.createdRow', { count: routines })
    )
    .exhaustive();
}

/** A code rewrite's usage, apart from every total: "12.3k tokens, not counted". */
export function upgradeNote(totals: UsageTotals): string {
  return t('routineUsage.upgradeNotCounted', {
    tokens: tokens(totalTokens(totals)),
  });
}

/** A model's name, or Web search for the searches recorded apart. */
export function modelName(model: string | null): string {
  return model === null ? t('routineUsage.webSearch') : modelLabel(model);
}

/** A window's dates: "Nov 1 – Nov 30". `to` is exclusive. */
export function rangeText(from: string, to: string): string {
  const format = new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
  });
  const start = new Date(from);
  const end = new Date(Math.max(start.getTime(), new Date(to).getTime() - 1));
  return format.formatRange(start, end);
}

/** A day in usage lists: "Today", "Yesterday" or "Nov 18". */
/** A bar's days, `Nov 3 – 9`, or its one day as `shortDay` writes it. */
export function shortDays(from: Date, to: Date): string {
  if (from.toDateString() === to.toDateString()) return shortDay(from);
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
  }).formatRange(from, to);
}

export function shortDay(date: Date): string {
  const today = new Date();
  if (date.toDateString() === today.toDateString())
    return t('routineUsage.today');
  return new Intl.DateTimeFormat(formatLocale(), {
    month: 'short',
    day: 'numeric',
  }).format(date);
}
