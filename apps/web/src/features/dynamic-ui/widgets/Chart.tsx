import { QueryChart } from '@app/features/database-query/components/query-chart';
import { createMemo } from 'solid-js';
import { chartData } from '../core/chart';
import type { WidgetOf } from '../view';

/** A bar or line chart of numbers the agent worked out, drawn as a saved query's chart is. */
export function Chart(props: WidgetOf<'chart'>) {
  const data = createMemo(() => chartData(props));
  return <QueryChart data={data()} />;
}
