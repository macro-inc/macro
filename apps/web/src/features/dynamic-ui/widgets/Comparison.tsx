import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import MinusIcon from '@icon/system/regular/minus.svg';
import { Badge, cn, Card as UiCard } from '@ui';
import { For, Show } from 'solid-js';
import type { ComparisonOption, WidgetOf } from '../view';
import { InlineText } from './InlineText';
import { WidgetFrame } from './WidgetFrame';

export type ComparisonProps = Omit<WidgetOf<'comparison'>, 'type'>;

/** Every fact label any option gives, in the order they first appear. */
export function factLabels(options: readonly ComparisonOption[]): string[] {
  const labels: string[] = [];
  for (const option of options) {
    for (const fact of option.facts ?? []) {
      if (!labels.includes(fact.label)) labels.push(fact.label);
    }
  }
  return labels;
}

/**
 * Two to four options side by side: each its name, a line about it, its
 * facts on rows that line up across the options, and its pros and cons. The
 * recommended one is marked. Where there is no room for them side by side
 * they stack, each still whole.
 */
export function Comparison(props: ComparisonProps) {
  const labels = () => factLabels(props.options);
  const hasPros = () => props.options.some((option) => option.pros?.length);
  const hasCons = () => props.options.some((option) => option.cons?.length);
  // Each option spans one row per part, on its siblings' rows (subgrid), so
  // a fact sits level with the same fact beside it.
  const rows = () =>
    1 + labels().length + (hasPros() ? 1 : 0) + (hasCons() ? 1 : 0);
  return (
    <WidgetFrame kind="comparison" title={props.title} summary={props.summary}>
      <div class="@container/compare">
        <div
          role="list"
          class={cn(
            'grid min-w-0 grid-cols-1 gap-x-2 gap-y-2',
            props.options.length === 2 && '@md/compare:grid-cols-2',
            props.options.length === 3 &&
              '@md/compare:grid-cols-2 @xl/compare:grid-cols-3',
            props.options.length >= 4 && '@md/compare:grid-cols-2'
          )}
        >
          <For each={props.options}>
            {(option) => (
              <OptionCard
                option={option}
                labels={labels()}
                rows={rows()}
                pros={hasPros()}
                cons={hasCons()}
              />
            )}
          </For>
        </div>
      </div>
    </WidgetFrame>
  );
}

/** The option's own badge, unless it only repeats "Recommended". */
function badge(option: ComparisonOption): string | undefined {
  const text = option.badge?.trim();
  if (!text) return undefined;
  const repeats =
    option.recommended &&
    text.toLocaleLowerCase() ===
      t('generativeUi.recommended').toLocaleLowerCase();
  return repeats ? undefined : text;
}

function OptionCard(props: {
  option: ComparisonOption;
  labels: string[];
  rows: number;
  pros: boolean;
  cons: boolean;
}) {
  const fact = (label: string) =>
    props.option.facts?.find((item) => item.label === label)?.value;
  return (
    <UiCard
      variant="filled"
      offset={1}
      role="listitem"
      aria-label={props.option.name}
      class={cn(
        'grid grid-rows-subgrid gap-y-2 rounded-lg p-3',
        props.option.recommended &&
          'border-accent/60 shadow-[0_0_0_1px_var(--color-accent-bg)]'
      )}
      style={{ 'grid-row': `span ${props.rows}` }}
    >
      <div class="flex min-w-0 flex-col gap-1">
        <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <span class="min-w-0 text-sm font-semibold leading-5 text-ink wrap-break-word">
            <InlineText text={props.option.name} />
          </span>
          <Show when={props.option.recommended}>
            <Badge variant="accent" size="xs">
              {t('generativeUi.recommended')}
            </Badge>
          </Show>
          <Show when={badge(props.option)}>
            <Badge variant="secondary" size="xs">
              {badge(props.option)}
            </Badge>
          </Show>
        </div>
        <Show when={props.option.summary}>
          <p class="text-xs leading-[18px] text-ink-muted wrap-break-word">
            <InlineText text={props.option.summary} />
          </p>
        </Show>
      </div>
      <For each={props.labels}>
        {(label) => (
          <div class="flex min-w-0 flex-col gap-0.5 border-t border-edge-muted pt-2">
            <span class="text-xxs font-medium tracking-wide text-ink-subtle uppercase">
              {label}
            </span>
            <span
              class={cn(
                'text-sm leading-5 wrap-break-word',
                fact(label) === undefined ? 'text-ink-extra-muted' : 'text-ink'
              )}
            >
              <InlineText text={fact(label) ?? '—'} />
            </span>
          </div>
        )}
      </For>
      <Show when={props.pros}>
        <Points
          label={t('generativeUi.pros')}
          items={props.option.pros ?? []}
          kind="pro"
        />
      </Show>
      <Show when={props.cons}>
        <Points
          label={t('generativeUi.cons')}
          items={props.option.cons ?? []}
          kind="con"
        />
      </Show>
    </UiCard>
  );
}

function Points(props: {
  label: string;
  items: string[];
  kind: 'pro' | 'con';
}) {
  return (
    <div class="flex min-w-0 flex-col gap-1 border-t border-edge-muted pt-2">
      <Show when={props.items.length > 0}>
        <span class="sr-only">{props.label}</span>
        <ul class="flex min-w-0 flex-col gap-1">
          <For each={props.items}>
            {(item) => (
              <li class="flex min-w-0 items-start gap-1.5 text-[13px] leading-[18px] text-ink">
                <span
                  class="flex h-[18px] shrink-0 items-center"
                  aria-hidden="true"
                >
                  <Show
                    when={props.kind === 'pro'}
                    fallback={<MinusIcon class="size-3.5 text-failure" />}
                  >
                    <CheckIcon class="size-3.5 text-success" />
                  </Show>
                </span>
                <span class="min-w-0 wrap-break-word">
                  <InlineText text={item} />
                </span>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </div>
  );
}
