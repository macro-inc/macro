/**
 * Chart editing: the chart type gallery, the data editor (a small
 * spreadsheet of categories and series), and the Chart Design tab.
 */

import {
  PopoverItem,
  PopoverLabel,
  RibbonGroup,
  RibbonPopover,
  RibbonTextButton,
} from '@core/component/OfficeRibbon/controls';
import type {
  ChartGrouping,
  ChartOutline,
  ChartStyle,
  ChartTypeKind,
  CombinedChartKind,
  EditableChartKind,
  LegendPosition,
  ShapeOutline,
} from '@core/pptx-engine/types';
import { fireAndForget } from '@core/util/fireAndForget';
import Plus from '@icon/system/regular/plus.svg';
import TableIcon from '@icon/system/regular/table.svg';
import Trash from '@icon/system/regular/trash.svg';
import X from '@icon/system/regular/x.svg';
import { Button } from '@ui/components/Button';
import { Dialog } from '@ui/components/Dialog';
import { createSignal, For, Index, type JSX, Show } from 'solid-js';
import { modulate } from '../core/palette';
import { useRibbon } from './ribbon/ribbon';

export interface ChartChoice {
  kind: ChartTypeKind;
  grouping?: ChartGrouping;
  style?: ChartStyle;
  label: string;
}

/** A chart type a new chart can be. */
export interface NewChartChoice extends ChartChoice {
  kind: EditableChartKind;
}

export interface ChartChoiceGroup<Choice extends ChartChoice> {
  group: string;
  choices: Choice[];
}

/** The types a new chart can be (Insert > Chart). */
export const CHART_CHOICES: ChartChoiceGroup<NewChartChoice>[] = [
  {
    group: 'Column',
    choices: [
      { kind: 'column', grouping: 'clustered', label: 'Clustered column' },
      { kind: 'column', grouping: 'stacked', label: 'Stacked column' },
      {
        kind: 'column',
        grouping: 'percentStacked',
        label: '100% stacked column',
      },
    ],
  },
  {
    group: 'Bar',
    choices: [
      { kind: 'bar', grouping: 'clustered', label: 'Clustered bar' },
      { kind: 'bar', grouping: 'stacked', label: 'Stacked bar' },
      { kind: 'bar', grouping: 'percentStacked', label: '100% stacked bar' },
    ],
  },
  {
    group: 'Line',
    choices: [
      { kind: 'line', grouping: 'standard', label: 'Line' },
      { kind: 'line', grouping: 'stacked', label: 'Stacked line' },
      { kind: 'line', grouping: 'percentStacked', label: '100% stacked line' },
    ],
  },
  {
    group: 'Area',
    choices: [
      { kind: 'area', grouping: 'standard', label: 'Area' },
      { kind: 'area', grouping: 'stacked', label: 'Stacked area' },
      { kind: 'area', grouping: 'percentStacked', label: '100% stacked area' },
    ],
  },
  {
    group: 'Pie',
    choices: [
      { kind: 'pie', label: 'Pie' },
      { kind: 'doughnut', label: 'Doughnut' },
    ],
  },
];

/** The types an existing chart can change to (Change Chart Type). */
export const CHART_TYPE_CHOICES: ChartChoiceGroup<ChartChoice>[] = [
  ...CHART_CHOICES,
  {
    group: 'X Y (scatter)',
    choices: [
      { kind: 'scatter', style: 'marker', label: 'Scatter' },
      {
        kind: 'scatter',
        style: 'smoothMarker',
        label: 'Scatter with smooth lines and markers',
      },
      { kind: 'scatter', style: 'smooth', label: 'Scatter with smooth lines' },
      {
        kind: 'scatter',
        style: 'lineMarker',
        label: 'Scatter with straight lines and markers',
      },
      { kind: 'scatter', style: 'line', label: 'Scatter with straight lines' },
      { kind: 'bubble', label: 'Bubble' },
    ],
  },
  {
    group: 'Radar',
    choices: [
      { kind: 'radar', style: 'standard', label: 'Radar' },
      { kind: 'radar', style: 'marker', label: 'Radar with markers' },
      { kind: 'radar', style: 'filled', label: 'Filled radar' },
    ],
  },
  {
    group: 'Stock and surface',
    choices: [
      {
        kind: 'stock',
        label: 'Stock (high-low-close, or open-high-low-close)',
      },
      { kind: 'surface', style: '3d', label: '3-D surface' },
      { kind: 'surface', style: 'wireframe3d', label: 'Wireframe 3-D surface' },
      { kind: 'surface', style: 'contour', label: 'Contour' },
      {
        kind: 'surface',
        style: 'wireframeContour',
        label: 'Wireframe contour',
      },
    ],
  },
];

/** Why `chart` can't become `choice`, when it can't. */
export function chartChoiceUnavailable(
  chart: ChartOutline | undefined,
  choice: ChartChoice
): string | undefined {
  const series = chart?.series.length ?? 0;
  if (choice.kind === 'stock' && (series < 3 || series > 4)) {
    return 'A stock chart needs 3 series (high, low, close) or 4 (open, high, low, close)';
  }
  return undefined;
}

/** A small drawing of a chart type. */
export function ChartIcon(props: { choice: ChartChoice; class?: string }) {
  const k = () => props.choice.kind;
  const g = () => props.choice.grouping;
  const bars = (horizontal: boolean): JSX.Element => {
    const sets =
      g() === 'stacked' || g() === 'percentStacked'
        ? [
            [9, 5],
            [12, 6],
            [7, 8],
          ]
        : [
            [9, 6],
            [12, 9],
            [6, 11],
          ];
    return (
      <For each={sets}>
        {([a, b], i) => {
          const full = g() === 'percentStacked' ? 14 : undefined;
          const at = 3 + i() * 5;
          if (g() === 'stacked' || g() === 'percentStacked') {
            const total = full ?? a + b;
            const first = full ? (a / (a + b)) * full : a;
            return horizontal ? (
              <>
                <rect
                  x="2"
                  y={at}
                  width={first}
                  height="3"
                  class="fill-accent"
                />
                <rect
                  x={2 + first}
                  y={at}
                  width={total - first}
                  height="3"
                  class="fill-accent/40"
                />
              </>
            ) : (
              <>
                <rect
                  x={at}
                  y={18 - first}
                  width="3"
                  height={first}
                  class="fill-accent"
                />
                <rect
                  x={at}
                  y={18 - total}
                  width="3"
                  height={total - first}
                  class="fill-accent/40"
                />
              </>
            );
          }
          return horizontal ? (
            <>
              <rect x="2" y={at} width={a} height="1.6" class="fill-accent" />
              <rect
                x="2"
                y={at + 1.7}
                width={b}
                height="1.6"
                class="fill-accent/40"
              />
            </>
          ) : (
            <>
              <rect
                x={at}
                y={18 - a}
                width="1.6"
                height={a}
                class="fill-accent"
              />
              <rect
                x={at + 1.7}
                y={18 - b}
                width="1.6"
                height={b}
                class="fill-accent/40"
              />
            </>
          );
        }}
      </For>
    );
  };
  return (
    <svg viewBox="0 0 20 20" class={props.class ?? 'size-5'}>
      <Show when={k() === 'column'}>{bars(false)}</Show>
      <Show when={k() === 'bar'}>{bars(true)}</Show>
      <Show when={k() === 'line'}>
        <polyline
          points="2,14 7,9 11,12 18,4"
          class="fill-none stroke-accent"
          stroke-width="1.6"
        />
        <Show when={g() !== 'standard'}>
          <polyline
            points="2,17 7,14 11,16 18,10"
            class="fill-none stroke-accent/50"
            stroke-width="1.6"
          />
        </Show>
      </Show>
      <Show when={k() === 'area'}>
        <polygon
          points="2,18 2,12 7,8 12,11 18,5 18,18"
          class="fill-accent/40"
        />
        <Show when={g() !== 'standard'}>
          <polygon
            points="2,18 2,15 7,13 12,15 18,11 18,18"
            class="fill-accent"
          />
        </Show>
      </Show>
      <Show when={k() === 'pie'}>
        <circle cx="10" cy="10" r="8" class="fill-accent/40" />
        <path d="M10 10 L10 2 A8 8 0 0 1 17.6 12.5 Z" class="fill-accent" />
      </Show>
      <Show when={k() === 'doughnut'}>
        <circle
          cx="10"
          cy="10"
          r="6"
          class="fill-none stroke-accent/40"
          stroke-width="4"
        />
        <path
          d="M10 4 A6 6 0 0 1 15.7 11.9"
          class="fill-none stroke-accent"
          stroke-width="4"
        />
      </Show>
      <Show when={k() === 'scatter'}>
        <ScatterIcon style={props.choice.style} />
      </Show>
      <Show when={k() === 'bubble'}>
        <circle cx="6" cy="12" r="3" class="fill-accent/40" />
        <circle cx="12" cy="7" r="4" class="fill-accent" />
        <circle cx="16" cy="14" r="2" class="fill-accent/60" />
      </Show>
      <Show when={k() === 'radar'}>
        <polygon
          points="10,2 17.6,7.5 14.7,16.5 5.3,16.5 2.4,7.5"
          class="fill-none stroke-ink-muted"
          stroke-width="0.6"
        />
        <polygon
          points="10,4 15,8 13,14 7,15 5,8"
          class={
            props.choice.style === 'filled'
              ? 'fill-accent/60 stroke-accent'
              : 'fill-none stroke-accent'
          }
          stroke-width="1.4"
        />
        <Show when={props.choice.style === 'marker'}>
          <For
            each={[
              [10, 4],
              [15, 8],
              [13, 14],
              [7, 15],
              [5, 8],
            ]}
          >
            {([x, y]) => <circle cx={x} cy={y} r="1.2" class="fill-accent" />}
          </For>
        </Show>
      </Show>
      <Show when={k() === 'stock'}>
        <For
          each={[
            [4, 5, 14, 9],
            [9, 3, 12, 6],
            [14, 6, 16, 12],
          ]}
        >
          {([x, high, low, close]) => (
            <>
              <line
                x1={x}
                y1={high}
                x2={x}
                y2={low}
                class="stroke-accent"
                stroke-width="1.2"
              />
              <line
                x1={x}
                y1={close}
                x2={x + 2}
                y2={close}
                class="stroke-accent"
                stroke-width="1.2"
              />
            </>
          )}
        </For>
      </Show>
      <Show when={k() === 'surface'}>
        <SurfaceIcon style={props.choice.style} />
      </Show>
      <Show when={k() !== 'radar'}>
        <line
          x1="1.5"
          y1="18.5"
          x2="18.5"
          y2="18.5"
          class="stroke-ink-muted"
          stroke-width="0.6"
        />
      </Show>
    </svg>
  );
}

function ScatterIcon(props: { style?: ChartStyle }) {
  const points = [
    [3, 15],
    [7, 11],
    [11, 12],
    [16, 5],
  ];
  const lines = () => props.style !== 'marker';
  const markers = () =>
    props.style === 'marker' ||
    props.style === 'lineMarker' ||
    props.style === 'smoothMarker';
  const smooth = () =>
    props.style === 'smooth' || props.style === 'smoothMarker';
  return (
    <>
      <Show when={lines()}>
        <Show
          when={smooth()}
          fallback={
            <polyline
              points={points.map((p) => p.join(',')).join(' ')}
              class="fill-none stroke-accent"
              stroke-width="1.2"
            />
          }
        >
          <path
            d="M3 15 C5 12 6 11 7 11 S10 13 11 12 S14 7 16 5"
            class="fill-none stroke-accent"
            stroke-width="1.2"
          />
        </Show>
      </Show>
      <Show when={markers()}>
        <For each={points}>
          {([x, y]) => <circle cx={x} cy={y} r="1.5" class="fill-accent" />}
        </For>
      </Show>
    </>
  );
}

function SurfaceIcon(props: { style?: ChartStyle }) {
  const wireframe = () =>
    props.style === 'wireframe3d' || props.style === 'wireframeContour';
  const contour = () =>
    props.style === 'contour' || props.style === 'wireframeContour';
  return (
    <Show
      when={!contour()}
      fallback={
        <>
          <ellipse
            cx="10"
            cy="10"
            rx="8"
            ry="6"
            class={
              wireframe() ? 'fill-none stroke-accent/50' : 'fill-accent/30'
            }
            stroke-width="1"
          />
          <ellipse
            cx="10"
            cy="10"
            rx="4"
            ry="3"
            class={wireframe() ? 'fill-none stroke-accent' : 'fill-accent'}
            stroke-width="1"
          />
        </>
      }
    >
      <path
        d="M2 14 L7 8 L12 11 L18 5 L18 13 L12 17 L7 14 Z"
        class={
          wireframe()
            ? 'fill-none stroke-accent'
            : 'fill-accent/50 stroke-accent'
        }
        stroke-width="1"
      />
      <path
        d="M7 8 L7 14 M12 11 L12 17"
        class="stroke-accent"
        stroke-width="0.8"
      />
    </Show>
  );
}

export function ChartGallery<Choice extends ChartChoice>(props: {
  groups: ChartChoiceGroup<Choice>[];
  current?: ChartOutline;
  onPick: (choice: Choice) => void;
  /** Why a choice can't be picked, when it can't. */
  unavailable?: (choice: Choice) => string | undefined;
}) {
  const isCurrent = (choice: Choice) => {
    const current = props.current;
    if (!current || current.kind !== choice.kind || choice.style) return false;
    return (
      (current.grouping ?? undefined) === (choice.grouping ?? current.grouping)
    );
  };
  return (
    <div class="flex min-w-64 flex-col gap-1" data-testid="pptx-chart-gallery">
      <For each={props.groups}>
        {(group) => (
          <div>
            <PopoverLabel>{group.group}</PopoverLabel>
            <div class="flex flex-wrap gap-1 px-1">
              <For each={group.choices}>
                {(choice) => {
                  const reason = () => props.unavailable?.(choice);
                  return (
                    <button
                      type="button"
                      title={reason() ?? choice.label}
                      aria-label={choice.label}
                      disabled={reason() !== undefined}
                      data-testid={`pptx-chart-${choice.kind}-${choice.grouping ?? choice.style ?? 'default'}`}
                      class="flex size-10 items-center justify-center rounded-md border border-edge-muted hover:border-accent hover:bg-ink/5 disabled:opacity-40 disabled:hover:border-edge-muted disabled:hover:bg-transparent"
                      classList={{
                        'border-accent bg-accent-bg': isCurrent(choice),
                      }}
                      onClick={() => props.onPick(choice)}
                    >
                      <ChartIcon choice={choice} class="size-7" />
                    </button>
                  );
                }}
              </For>
            </div>
          </div>
        )}
      </For>
    </div>
  );
}

/** The types a series of a combination chart can take. */
const COMBO_KINDS: { kind: CombinedChartKind; label: string }[] = [
  { kind: 'column', label: 'Clustered column' },
  { kind: 'bar', label: 'Clustered bar' },
  { kind: 'line', label: 'Line' },
  { kind: 'area', label: 'Area' },
];

/** Whether every plot of `chart` can take part in a combination. */
export function chartCombines(chart: ChartOutline | undefined): boolean {
  return (
    !!chart?.plots.length &&
    chart.plots.every((p) => COMBO_KINDS.some((c) => c.kind === p.kind))
  );
}

/** PowerPoint's Combo chart: each series' chart type and axis. */
export function ComboPanel(props: {
  chart: ChartOutline;
  onChange: (
    series: number,
    kind: CombinedChartKind,
    secondary: boolean
  ) => void;
}) {
  return (
    <div class="flex w-72 flex-col gap-1 p-1" data-testid="pptx-chart-combo">
      <PopoverLabel>Chart type and axis for each series</PopoverLabel>
      <For each={props.chart.series}>
        {(series, i) => {
          const plot = () => props.chart.plots[series.plot];
          const secondary = () => !!plot()?.secondaryAxis;
          return (
            <div
              class="flex items-center gap-1"
              data-testid={`pptx-chart-combo-series-${i()}`}
            >
              <span class="min-w-0 flex-1 truncate text-xs">{series.name}</span>
              <For each={COMBO_KINDS}>
                {(option) => (
                  <button
                    type="button"
                    title={option.label}
                    aria-label={`${series.name}: ${option.label}`}
                    aria-pressed={plot()?.kind === option.kind}
                    data-testid={`pptx-chart-combo-${i()}-${option.kind}`}
                    class="flex size-7 items-center justify-center rounded-md border border-edge-muted hover:border-accent hover:bg-ink/5"
                    classList={{
                      'border-accent bg-accent-bg':
                        plot()?.kind === option.kind,
                    }}
                    onClick={() =>
                      props.onChange(i(), option.kind, secondary())
                    }
                  >
                    <ChartIcon
                      choice={{
                        kind: option.kind,
                        grouping:
                          option.kind === 'line' || option.kind === 'area'
                            ? 'standard'
                            : 'clustered',
                        label: option.label,
                      }}
                      class="size-5"
                    />
                  </button>
                )}
              </For>
              <label class="flex items-center gap-1 text-xs">
                <input
                  type="checkbox"
                  checked={secondary()}
                  aria-label={`${series.name}: secondary axis`}
                  data-testid={`pptx-chart-combo-${i()}-secondary`}
                  onChange={(e) => {
                    const kind = plot()?.kind;
                    const combined = COMBO_KINDS.find(
                      (c) => c.kind === kind
                    )?.kind;
                    props.onChange(
                      i(),
                      combined ?? 'column',
                      e.currentTarget.checked
                    );
                  }}
                />
                Secondary
              </label>
            </div>
          );
        }}
      </For>
    </div>
  );
}

/** Sample data for a new chart, as PowerPoint inserts. */
export function sampleChartData() {
  return {
    categories: ['Category 1', 'Category 2', 'Category 3', 'Category 4'],
    series: [
      { name: 'Series 1', values: [4.3, 2.5, 3.5, 4.5] },
      { name: 'Series 2', values: [2.4, 4.4, 1.8, 2.8] },
      { name: 'Series 3', values: [2, 2, 3, 5] },
    ],
  };
}

/** Parses a typed cell into a number (blank → null). */
function parseNumber(text: string): number | null | undefined {
  const t = text.trim().replace(/,/g, '');
  if (!t) return null;
  const pct = t.endsWith('%');
  const n = Number(pct ? t.slice(0, -1) : t.replace(/^\$/, ''));
  if (!Number.isFinite(n)) return undefined;
  return pct ? n / 100 : n;
}

/**
 * The chart's data as a grid: categories down the first column, series
 * across the first row. Pasting tab-separated cells fills the grid.
 */
export function ChartDataEditor(props: {
  shape: ShapeOutline;
  readonly: boolean;
  onApply: (data: {
    categories: string[];
    series: { name: string; values: (number | null)[] }[];
  }) => Promise<unknown>;
  onClose: () => void;
}) {
  const chart = () => props.shape.chart;
  // rows[0] = header (corner, series names); rows[i] = category, values...
  const initial = (): string[][] => {
    const c = chart();
    if (!c)
      return [
        ['', 'Series 1'],
        ['Category 1', ''],
      ];
    return [
      ['', ...c.series.map((s) => s.name)],
      ...c.categories.map((cat, i) => [
        cat,
        ...c.series.map((s) => {
          const v = s.values[i];
          // Excel shows 15 significant digits, which hides binary float
          // noise such as 6.478000000000002.
          return v === null || v === undefined
            ? ''
            : String(Number(v.toPrecision(15)));
        }),
      ]),
    ];
  };
  const [grid, setGrid] = createSignal(initial());
  const [error, setError] = createSignal<string>();
  const [busy, setBusy] = createSignal(false);
  const rows = () => grid().length;
  const cols = () => grid()[0]?.length ?? 0;

  const setCell = (r: number, c: number, value: string) =>
    setGrid((g) =>
      g.map((row, i) =>
        i === r ? row.map((v, j) => (j === c ? value : v)) : row
      )
    );

  const addRow = () =>
    setGrid((g) => [
      ...g,
      [`Category ${g.length}`, ...Array(cols() - 1).fill('')],
    ]);
  const addSeries = () =>
    setGrid((g) =>
      g.map((row, i) => [...row, i === 0 ? `Series ${cols()}` : ''])
    );
  const removeRow = (r: number) =>
    rows() > 2 && setGrid((g) => g.filter((_, i) => i !== r));
  const removeSeries = (c: number) =>
    cols() > 2 && setGrid((g) => g.map((row) => row.filter((_, j) => j !== c)));

  const onPaste = (r: number, c: number, e: ClipboardEvent) => {
    const text = e.clipboardData?.getData('text/plain') ?? '';
    if (!text.includes('\t') && !text.includes('\n')) return;
    e.preventDefault();
    const lines = text
      .replace(/\r/g, '')
      .replace(/\n$/, '')
      .split('\n')
      .map((l) => l.split('\t'));
    setGrid((g) => {
      const next = g.map((row) => [...row]);
      const width = Math.max(
        cols(),
        c + Math.max(...lines.map((l) => l.length))
      );
      while (next.length < r + lines.length) next.push(Array(width).fill(''));
      for (const row of next) while (row.length < width) row.push('');
      lines.forEach((line, i) =>
        line.forEach((v, j) => (next[r + i][c + j] = v))
      );
      return next;
    });
  };

  const apply = async () => {
    const g = grid();
    const categories = g.slice(1).map((row) => row[0]);
    const series: { name: string; values: (number | null)[] }[] = [];
    for (let c = 1; c < cols(); c++) {
      const values: (number | null)[] = [];
      for (let r = 1; r < rows(); r++) {
        const v = parseNumber(g[r][c] ?? '');
        if (v === undefined) {
          setError(
            `"${g[r][c]}" in ${g[0][c] || `column ${c + 1}`} is not a number.`
          );
          return;
        }
        // An untouched value keeps its exact digits, not the shown ones.
        const original = chart()?.series[c - 1]?.values[r - 1];
        values.push(
          typeof original === 'number' && v === Number(original.toPrecision(15))
            ? original
            : v
        );
      }
      series.push({ name: g[0][c] || `Series ${c}`, values });
    }
    setError(undefined);
    setBusy(true);
    try {
      await props.onApply({ categories, series });
      props.onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => !open && props.onClose()}
      class="w-[min(720px,92vw)]"
    >
      <div class="flex flex-col gap-3 p-4" data-testid="pptx-chart-data">
        <div class="flex items-center justify-between">
          <h2 class="flex items-center gap-2 font-semibold text-ink text-sm">
            <TableIcon class="size-4" />
            Edit chart data
          </h2>
          <Button
            aria-label="Close"
            tooltip="Close"
            size="icon-sm"
            variant="ghost"
            onClick={props.onClose}
          >
            <X class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          </Button>
        </div>
        <Show when={chart() && !chart()!.editable}>
          <p class="rounded-md bg-ink/5 p-2 text-ink-muted text-xs">
            This chart's data can't be changed here (combination charts and
            scatter, bubble, stock, surface, and radar charts are not supported
            yet).
          </p>
        </Show>
        <div class="max-h-[55vh] overflow-auto rounded-md border border-edge-muted">
          <table class="w-full border-collapse text-xs">
            <tbody>
              <Index each={grid()}>
                {(row, r) => (
                  <tr class="group">
                    <Index each={row()}>
                      {(value, c) => (
                        <td
                          class="border border-edge-muted p-0"
                          classList={{
                            'bg-ink/5 font-medium': r === 0 || c === 0,
                            'min-w-28': c === 0,
                            'min-w-20': c > 0,
                          }}
                        >
                          <Show
                            when={!(r === 0 && c === 0)}
                            fallback={
                              <span class="block h-7 px-1.5 leading-7 text-ink-muted" />
                            }
                          >
                            <input
                              class="h-7 w-full min-w-0 border-0 bg-transparent px-1.5 text-xs text-ink outline-none focus:bg-accent-bg"
                              classList={{
                                'text-right tabular-nums': r > 0 && c > 0,
                              }}
                              aria-label={
                                r === 0
                                  ? `Series ${c} name`
                                  : c === 0
                                    ? `Category ${r}`
                                    : `${grid()[0][c] || `Series ${c}`}, ${grid()[r][0] || `row ${r}`}`
                              }
                              data-testid={`pptx-chart-cell-${r}-${c}`}
                              value={value()}
                              disabled={props.readonly}
                              onInput={(e) =>
                                setCell(r, c, e.currentTarget.value)
                              }
                              onPaste={(e) => onPaste(r, c, e)}
                              onKeyDown={(e) => {
                                e.stopPropagation();
                                const move = (dr: number, dc: number) => {
                                  e.preventDefault();
                                  const el =
                                    document.querySelector<HTMLInputElement>(
                                      `[data-testid="pptx-chart-cell-${r + dr}-${c + dc}"]`
                                    );
                                  el?.focus();
                                  el?.select();
                                };
                                if (e.key === 'Enter')
                                  move(e.shiftKey ? -1 : 1, 0);
                                else if (e.key === 'ArrowDown') move(1, 0);
                                else if (e.key === 'ArrowUp') move(-1, 0);
                              }}
                            />
                          </Show>
                        </td>
                      )}
                    </Index>
                    <td class="w-7 border-0 p-0">
                      <Show when={r > 0 && rows() > 2 && !props.readonly}>
                        <button
                          type="button"
                          class="invisible flex size-7 items-center justify-center text-ink-muted hover:text-failure group-hover:visible"
                          aria-label={`Remove ${grid()[r][0] || `row ${r}`}`}
                          onClick={() => removeRow(r)}
                        >
                          <Trash class="size-3.5" />
                        </button>
                      </Show>
                    </td>
                  </tr>
                )}
              </Index>
              <tr>
                <td class="border-0 p-0" />
                <Index each={grid()[0]?.slice(1) ?? []}>
                  {(_, i) => (
                    <td class="border-0 p-0 text-center">
                      <Show when={cols() > 2 && !props.readonly}>
                        <button
                          type="button"
                          class="text-ink-muted text-xs hover:text-failure"
                          aria-label={`Remove ${grid()[0][i + 1] || 'series'}`}
                          onClick={() => removeSeries(i + 1)}
                        >
                          Remove
                        </button>
                      </Show>
                    </td>
                  )}
                </Index>
              </tr>
            </tbody>
          </table>
        </div>
        <Show when={error()}>
          <p class="text-failure text-xs">{error()}</p>
        </Show>
        <div class="flex items-center gap-2">
          <Button
            size="sm"
            variant="secondary"
            disabled={props.readonly}
            onClick={addRow}
          >
            <Plus class="size-3 touch:size-6 shrink-0 pointer-events-none" />
            Category
          </Button>
          <Button
            size="sm"
            variant="secondary"
            disabled={props.readonly}
            onClick={addSeries}
          >
            <Plus class="size-3 touch:size-6 shrink-0 pointer-events-none" />
            Series
          </Button>
          <span class="flex-1 text-ink-muted text-xs">
            Tip: paste cells from a spreadsheet.
          </span>
          <Button size="sm" variant="ghost" onClick={props.onClose}>
            Cancel
          </Button>
          <Button
            size="sm"
            variant="primary"
            data-testid="pptx-chart-apply"
            disabled={
              props.readonly || busy() || (chart() ? !chart()!.editable : false)
            }
            onClick={() => fireAndForget(apply(), 'pptx-editor')}
          >
            Apply
          </Button>
        </div>
      </div>
    </Dialog>
  );
}

const LEGEND_POSITIONS: [LegendPosition | 'none', string][] = [
  ['none', 'None'],
  ['right', 'Right'],
  ['top', 'Top'],
  ['left', 'Left'],
  ['bottom', 'Bottom'],
];

/** The contextual Chart Design tab for the selected chart. */
export function ChartDesignTab(props: {
  shape: ShapeOutline;
  onEditData: () => void;
}) {
  const env = useRibbon();
  const c = env.commands;
  const chart = () => props.shape.chart;
  const ro = () => env.readonly();
  const accents = () =>
    (env.deck()?.themeColors ?? []).filter(([slot]) =>
      slot.startsWith('accent')
    );
  const palettes = () => {
    const base = accents();
    const colorful = base.map(([slot]) => slot);
    const mono = base.map(([slot, css]) => ({
      label: `Monochromatic ${slot.replace('accent', 'accent ')}`,
      colors: [1, 0.75, 0.5, 0.4, 0.6, 0.8].map((m, i) =>
        i < 3
          ? modulate(css.replace('#', ''), m)
          : modulate(css.replace('#', ''), m, 1 - m)
      ),
    }));
    return [{ label: 'Colorful', colors: colorful }, ...mono];
  };
  return (
    <>
      <RibbonGroup label="Chart layouts">
        <RibbonPopover
          large
          label="Chart title"
          text="Title"
          icon={<span class="sr-only">Title</span>}
          disabled={ro()}
        >
          {(close) => (
            <div class="flex min-w-56 flex-col gap-1">
              <PopoverItem
                label="None"
                onClick={() => {
                  close();
                  fireAndForget(c.formatChart({ title: '' }), 'pptx-editor');
                }}
              />
              <form
                class="flex gap-1 p-1"
                onSubmit={(e) => {
                  e.preventDefault();
                  const value = new FormData(e.currentTarget).get('title');
                  close();
                  fireAndForget(
                    c.formatChart({ title: String(value ?? '') }),
                    'pptx-editor'
                  );
                }}
              >
                <input
                  name="title"
                  aria-label="Chart title"
                  value={chart()?.title ?? 'Chart title'}
                  class="h-7 min-w-0 flex-1 rounded-md border border-edge-muted bg-input px-2 text-xs"
                  onKeyDown={(e) => e.stopPropagation()}
                />
                <Button size="xs" variant="secondary" type="submit">
                  Set
                </Button>
              </form>
            </div>
          )}
        </RibbonPopover>
        <RibbonPopover
          large
          label="Legend"
          text="Legend"
          icon={<span class="sr-only">Legend</span>}
          disabled={ro()}
        >
          {(close) => (
            <div class="flex min-w-36 flex-col">
              <For each={LEGEND_POSITIONS}>
                {([pos, label]) => (
                  <PopoverItem
                    label={label}
                    active={(chart()?.legend ?? 'none') === pos}
                    onClick={() => {
                      close();
                      fireAndForget(
                        c.formatChart({ legend: pos }),
                        'pptx-editor'
                      );
                    }}
                  />
                )}
              </For>
            </div>
          )}
        </RibbonPopover>
        <RibbonTextButton
          large
          aria-label="Data labels"
          aria-pressed={!!chart()?.dataLabels}
          disabled={ro()}
          onClick={() =>
            fireAndForget(
              c.formatChart({ dataLabels: !chart()?.dataLabels }),
              'pptx-editor'
            )
          }
        >
          Data labels
        </RibbonTextButton>
      </RibbonGroup>
      <RibbonGroup label="Chart styles">
        <RibbonPopover
          large
          label="Change colors"
          text="Colors"
          icon={
            <span class="flex gap-px">
              <For each={accents().slice(0, 3)}>
                {([, css]) => (
                  <span
                    class="h-3 w-1 rounded-sm"
                    style={{ background: css }}
                  />
                )}
              </For>
            </span>
          }
          disabled={ro()}
        >
          {(close) => (
            <div class="flex min-w-60 flex-col">
              <For each={palettes()}>
                {(p) => (
                  <button
                    type="button"
                    class="flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-xs hover:bg-ink/5"
                    onClick={() => {
                      close();
                      const n = chart()?.series.length ?? 0;
                      fireAndForget(
                        c.formatChart({
                          seriesColors: Array.from({ length: n }, (_, i) => ({
                            series: i,
                            color: p.colors[i % p.colors.length],
                          })),
                        }),
                        'pptx-editor'
                      );
                    }}
                  >
                    <span class="flex gap-px">
                      <For each={p.colors}>
                        {(color) => {
                          const css = color.startsWith('accent')
                            ? accents().find(([s]) => s === color)?.[1]
                            : `#${color}`;
                          return (
                            <span
                              class="size-3 rounded-sm"
                              style={{ background: css }}
                            />
                          );
                        }}
                      </For>
                    </span>
                    {p.label}
                  </button>
                )}
              </For>
            </div>
          )}
        </RibbonPopover>
      </RibbonGroup>
      <RibbonGroup label="Data">
        <RibbonTextButton
          large
          aria-label="Edit data"
          disabled={ro()}
          data-testid="pptx-chart-edit-data"
          onClick={props.onEditData}
        >
          <TableIcon class="size-4" />
          Edit data
        </RibbonTextButton>
      </RibbonGroup>
      <RibbonGroup label="Type">
        <RibbonPopover
          large
          label="Change chart type"
          text="Change chart type"
          icon={<span class="sr-only">Change chart type</span>}
          disabled={ro() || !chart()?.editable}
          testId="pptx-chart-type"
        >
          {(close) => (
            <ChartGallery
              groups={CHART_TYPE_CHOICES}
              current={chart()}
              unavailable={(choice) => chartChoiceUnavailable(chart(), choice)}
              onPick={(choice) => {
                close();
                fireAndForget(
                  c.setChartType(choice.kind, choice.grouping, choice.style),
                  'pptx-editor'
                );
              }}
            />
          )}
        </RibbonPopover>
        <RibbonPopover
          label="Combo"
          text="Combo"
          icon={<span class="sr-only">Combo</span>}
          disabled={ro() || !chart()?.editable || !chartCombines(chart())}
          testId="pptx-chart-combo-open"
        >
          {() => (
            <Show when={chart()}>
              {(current) => (
                <ComboPanel
                  chart={current()}
                  onChange={(series, kind, secondary) =>
                    fireAndForget(
                      c.setSeriesChartType(series, kind, secondary),
                      'pptx-editor'
                    )
                  }
                />
              )}
            </Show>
          )}
        </RibbonPopover>
      </RibbonGroup>
    </>
  );
}
