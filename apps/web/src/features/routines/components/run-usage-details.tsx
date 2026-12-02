import { t } from '@app/lib/i18n';
import type { RunUsage } from '@service-scheduled-action/generated/schemas';
import { For, Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { StepDraft } from '../core/routine-steps';
import {
  hasUsage,
  type RunStepRow,
  runBilledTotal,
  runModelRows,
  runStepRows,
  type StepLabel,
  tokensIn,
  type UsageUnit,
} from '../core/usage';
import {
  atLeast,
  modelName,
  stepLabelName,
  tokens,
  tokensInOut,
  upgradeNote,
  usageShort,
} from './usage-text';

/** The step's number in the run, when it has one. */
function stepNumber(label: StepLabel): number | undefined {
  return match(label)
    .with({ kind: 'code' }, ({ index }) => (index < 0 ? undefined : index + 1))
    .with({ kind: 'askAi' }, ({ index }) =>
      index === undefined ? undefined : index + 1
    )
    .otherwise(() => undefined);
}

/** A step's own title, without its number. */
function stepTitleText(label: StepLabel): string {
  return match(label)
    .with({ kind: 'code' }, ({ title }) => title || t('routineUsage.stepCode'))
    .with(
      { kind: 'askAi' },
      ({ title }) => title || t('routineUsage.stepAskAi')
    )
    .otherwise(() => stepLabelName(label));
}

function stepDetail(
  row: RunStepRow,
  toolCalls: (index: number) => number | undefined
): string {
  const models = row.models.map((model) => modelName(model));
  return match(row.label)
    .with({ kind: 'code' }, () =>
      [
        t('routineUsage.codeCalls', { count: row.totals.calls }),
        ...models,
      ].join(' · ')
    )
    .with({ kind: 'askAi' }, ({ index }) => {
      const calls = index === undefined ? undefined : toolCalls(index);
      return [
        t('routineUsage.stepAskAi'),
        ...models,
        calls ? t('routineUsage.toolCalls', { count: calls }) : undefined,
      ]
        .filter(Boolean)
        .join(' · ');
    })
    .with({ kind: 'upgrade' }, () => upgradeNote(row.totals))
    .otherwise(() => models.join(' · '));
}

/**
 * What one run spent on AI: in all, by step and by model, with the chat
 * after it apart.
 */
export function RunUsageDetails(props: {
  usage: RunUsage;
  unit: UsageUnit;
  /** The steps of the configuration the run used, when the routine still has it. */
  steps?: StepDraft[];
  /** Tools an Ask AI step at `index` used, when the run recorded it. */
  toolCalls: (index: number) => number | undefined;
  /** The routine, which what the run created bills to. */
  routineName: string;
  /** The run created routines. */
  created: boolean;
}) {
  const steps = () => runStepRows(props.usage, props.steps);
  const models = () => runModelRows(props.usage, props.unit);
  // Code rewrites in the run show in their step, not in what it counted.
  const total = () => runBilledTotal(props.usage);
  return (
    <div class="grid min-w-0 text-sm">
      <div class="grid gap-0.5 px-4 pb-3 pt-3.5">
        <p class="flex flex-wrap items-baseline gap-x-2">
          <span class="text-xl font-semibold tabular-nums text-ink">
            {atLeast(
              usageShort(total(), props.unit),
              props.usage.partial
            )}
          </span>
          <span class="text-ink-muted">
            {props.unit.kind === 'allowance'
              ? t('routineUsage.runOfAllowance')
              : t('routineUsage.runTokensLabel')}
          </span>
        </p>
        <p class="text-xs text-ink-muted">
          {t('routineUsage.runTokens', {
            tokensIn: tokens(tokensIn(total())),
            tokensOut: tokens(total().outputTokens),
          })}
        </p>
        <Show when={props.usage.partial}>
          <p class="text-xs text-ink-muted">{t('routineUsage.runPartial')}</p>
        </Show>
      </div>
      <Show
        when={hasUsage(props.usage.total)}
        fallback={
          <p class="border-t border-edge-muted px-4 py-3 text-ink-muted">
            {t('routineUsage.runNone')}
          </p>
        }
      >
        <section class="grid gap-1 border-t border-edge-muted px-4 py-3">
          <h3 class="text-xs text-ink-muted">{t('routineUsage.byStep')}</h3>
          <ul class="grid gap-2">
            <For each={steps()}>
              {(row) => (
                <li class="grid grid-cols-[1rem_minmax(0,1fr)_auto] items-center gap-x-3">
                  <span class="text-xs tabular-nums text-ink-muted">
                    {stepNumber(row.label) ?? ''}
                  </span>
                  <span class="grid min-w-0">
                    <span class="truncate text-ink">
                      {stepTitleText(row.label)}
                    </span>
                    <span class="truncate text-xs text-ink-muted">
                      {stepDetail(row, props.toolCalls)}
                    </span>
                  </span>
                  <span class="tabular-nums text-ink">
                    {row.label.kind === 'upgrade'
                      ? '–'
                      : usageShort(row.totals, props.unit)}
                  </span>
                </li>
              )}
            </For>
          </ul>
        </section>
        <section class="grid gap-1 border-t border-edge-muted px-4 py-3">
          <h3 class="text-xs text-ink-muted">{t('routineUsage.byModel')}</h3>
          <ul class="grid gap-1.5">
            <For each={models()}>
              {(row) => (
                <li class="grid grid-cols-[minmax(0,1fr)_auto_auto] items-baseline gap-x-3">
                  <span class="truncate text-ink">{modelName(row.model)}</span>
                  <span class="text-xs tabular-nums text-ink-muted">
                    {row.model === null
                      ? t('routineUsage.searches', { count: row.totals.calls })
                      : tokensInOut(row.totals)}
                  </span>
                  <span class="tabular-nums text-ink">
                    {usageShort(row.totals, props.unit)}
                  </span>
                </li>
              )}
            </For>
          </ul>
        </section>
      </Show>
      <Show when={hasUsage(props.usage.followUp) || props.created}>
        <div class="grid gap-1.5 border-t border-edge-muted px-4 py-3">
          <Show when={hasUsage(props.usage.followUp)}>
            <p class="flex items-baseline justify-between gap-3">
              <span class="text-ink">{t('routineUsage.followUp')}</span>
              <span class="text-xs tabular-nums text-ink-muted">
                {t('routineUsage.notCounted', {
                  amount: usageShort(props.usage.followUp, props.unit),
                })}
              </span>
            </p>
          </Show>
          <Show when={props.created}>
            <p class="text-xs text-ink-muted">
              {t('routineUsage.createdNote', { name: props.routineName })}
            </p>
          </Show>
        </div>
      </Show>
    </div>
  );
}
