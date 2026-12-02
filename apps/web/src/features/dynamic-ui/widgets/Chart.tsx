import { PlotChart } from '@app/features/database-query/components/plot-chart';
import { QueryChart } from '@app/features/database-query/components/query-chart';
import { createElementSize } from '@solid-primitives/resize-observer';
import { createMemo, createSignal, Match, Show, Switch } from 'solid-js';
import { match } from 'ts-pattern';
import { useGenerativeUi } from '../context/generative-ui';
import { chartData } from '../core/chart';
import { generativeChartData, seriesPalette } from '../core/generative-chart';
import type { ChartKind, WidgetOf } from '../view';
import { Donut } from './Donut';
import { WidgetFrame } from './WidgetFrame';

type ChartProps = WidgetOf<'chart'>;

function kindLabel(kind: ChartKind): string {
  return match(kind)
    .with('bar', () => 'Bar chart')
    .with('line', () => 'Line chart')
    .with('area', () => 'Area chart')
    .with('donut', () => 'Donut chart')
    .exhaustive((): string => 'Chart');
}

/**
 * Numbers the agent worked out, drawn as a saved query's chart is. With
 * generative UI on it sits in the agent chat's card with its subtitle, and
 * draws areas, donuts, stacks, rows, formatted values and a goal line.
 */
export function Chart(props: ChartProps) {
  const state = useGenerativeUi();
  const data = createMemo(() => chartData(props));
  // The chart predates generative UI: until the flag answers it draws as it
  // always has, never blank.
  return (
    <Show when={state() === 'on'} fallback={<QueryChart data={data()} />}>
      <GenerativeChart chart={props} />
    </Show>
  );
}

function GenerativeChart(props: { chart: ChartProps }) {
  const [element, setElement] = createSignal<HTMLElement>();
  const size = createElementSize(element);
  const width = () => Math.max(180, size.width || 346);
  const data = createMemo(() => generativeChartData(props.chart, width()));
  const label = () =>
    [
      `${props.chart.title}. ${kindLabel(props.chart.kind)}.`,
      props.chart.summary,
    ]
      .filter(Boolean)
      .join(' ');
  return (
    <WidgetFrame
      kind="chart"
      title={props.chart.title}
      subtitle={props.chart.subtitle}
      summary={props.chart.summary}
    >
      <div ref={setElement} class="min-w-0">
        <Switch>
          <Match when={props.chart.kind === 'donut'}>
            <Donut
              label={label()}
              format={props.chart.format}
              slices={props.chart.labels.map((name, index) => ({
                label: name,
                value: props.chart.series[0]?.values[index] ?? 0,
              }))}
            />
          </Match>
          <Match when={props.chart.kind !== 'donut'}>
            <PlotChart
              data={data()}
              width={width()}
              label={label()}
              palette={seriesPalette(props.chart.series.map((s) => s.name))}
            />
          </Match>
        </Switch>
      </div>
    </WidgetFrame>
  );
}
