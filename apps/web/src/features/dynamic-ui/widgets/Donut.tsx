import { CHART_PALETTE } from '@app/features/database-query/core/chart-palette';
import { t } from '@app/lib/i18n';
import { cn } from '@ui';
import { arc, type PieArcDatum, pie } from 'd3-shape';
import { createMemo, createSignal, For } from 'solid-js';
import { formatNumber } from '../core/format';
import type { NumberFormat } from '../view';

export type DonutSlice = { label: string; value: number };

const DIAMETER = 168;
const THICKNESS = 26;

/**
 * Parts of one whole as a ring, the total in its middle and a legend that
 * gives each part's amount and share. Pointing at a slice or its legend row
 * shows that part in the middle instead.
 */
export function Donut(props: {
  slices: DonutSlice[];
  format?: NumberFormat | null;
  label: string;
}) {
  const [active, setActive] = createSignal<number>();
  const slices = createMemo(() =>
    props.slices.map((slice) => ({
      ...slice,
      value: Math.max(0, slice.value),
    }))
  );
  const total = () => slices().reduce((sum, slice) => sum + slice.value, 0);
  const arcs = createMemo(() =>
    pie<DonutSlice>()
      .sort(null)
      .padAngle(slices().length > 1 ? 0.018 : 0)
      .value((slice) => slice.value)(slices())
  );
  const radius = DIAMETER / 2;
  const path = arc<PieArcDatum<DonutSlice>>()
    .innerRadius(radius - THICKNESS)
    .outerRadius(radius)
    .cornerRadius(2);
  const value = (amount: number) => formatNumber(amount, props.format);
  const share = (amount: number) =>
    formatNumber(total() > 0 ? amount / total() : 0, {
      style: 'percent',
      decimals: 0,
    });
  const shown = () => {
    const index = active();
    return index === undefined ? undefined : slices()[index];
  };
  return (
    <div class="@container/donut">
      <div class="flex min-w-0 flex-col items-center gap-4 @md/donut:flex-row @md/donut:items-center @md/donut:gap-6">
        <div
          role="img"
          aria-label={props.label}
          class="relative shrink-0"
          style={{ width: `${DIAMETER}px`, height: `${DIAMETER}px` }}
        >
          <svg
            viewBox={`${-radius} ${-radius} ${DIAMETER} ${DIAMETER}`}
            width={DIAMETER}
            height={DIAMETER}
            class="block"
            aria-hidden="true"
            onPointerLeave={() => setActive()}
          >
            <For each={arcs()}>
              {(slice, index) => (
                <path
                  data-slice
                  d={path(slice) ?? ''}
                  fill={CHART_PALETTE[index() % CHART_PALETTE.length]}
                  class="transition-opacity duration-150 motion-reduce:transition-none"
                  opacity={
                    active() !== undefined && active() !== index() ? 0.35 : 1
                  }
                  onPointerEnter={() => setActive(index())}
                />
              )}
            </For>
          </svg>
          <div class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center px-8 text-center">
            <span class="max-w-full truncate text-lg font-semibold leading-6 text-ink">
              {value(shown()?.value ?? total())}
            </span>
            <span class="max-w-full truncate text-xs leading-4 text-ink-muted">
              {shown()?.label ?? t('generativeUi.total')}
            </span>
          </div>
        </div>
        <ul class="flex w-full min-w-0 flex-1 flex-col gap-0.5">
          <For each={slices()}>
            {(slice, index) => (
              <li
                class={cn(
                  'flex min-w-0 items-center gap-2.5 rounded-md px-2 py-1.5 text-sm transition-opacity duration-150 motion-reduce:transition-none',
                  active() !== undefined && active() !== index() && 'opacity-50'
                )}
                onPointerEnter={() => setActive(index())}
                onPointerLeave={() => setActive()}
              >
                <span
                  class="size-2.5 shrink-0 rounded-[3px]"
                  style={{
                    'background-color':
                      CHART_PALETTE[index() % CHART_PALETTE.length],
                  }}
                  aria-hidden="true"
                />
                <span class="min-w-0 flex-1 truncate text-ink">
                  {slice.label}
                </span>
                <span class="shrink-0 tabular-nums text-ink">
                  {value(slice.value)}
                </span>
                <span class="w-10 shrink-0 text-right text-xs tabular-nums text-ink-muted">
                  {share(slice.value)}
                </span>
              </li>
            )}
          </For>
        </ul>
      </div>
    </div>
  );
}
