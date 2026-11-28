import { For } from 'solid-js';
import { Compose } from '../render';
import type { View } from '../view';

/** Made-up numbers, as an agent would present them after counting. */
const DAYS = Array.from({ length: 14 }, (_, index) => {
  const day = new Date(2026, 10, 7 + index);
  const month = String(day.getMonth() + 1).padStart(2, '0');
  const date = String(day.getDate()).padStart(2, '0');
  return `${day.getFullYear()}-${month}-${date}`;
});
const TRIALS = [3, 5, 4, 8, 6, 2, 1, 7, 9, 6, 5, 8, 4, 6];
const PAID = [1, 1, 0, 2, 2, 0, 0, 3, 2, 1, 2, 3, 1, 2];

export const CHART_VIEWS: View[] = [
  {
    widgets: [
      {
        type: 'md',
        markdown: '**76 trials** started in the last two weeks.',
      },
      {
        type: 'chart',
        kind: 'bar',
        title: 'Trial starts per day',
        labels: DAYS,
        series: [{ name: 'Trials', values: TRIALS }],
      },
    ],
  },
  {
    title: 'Trials and conversions',
    widgets: [
      {
        type: 'chart',
        kind: 'line',
        title: 'Trials and conversions',
        labels: DAYS,
        series: [
          { name: 'Trials', values: TRIALS },
          { name: 'Paid', values: PAID },
        ],
      },
    ],
  },
  {
    widgets: [
      {
        type: 'chart',
        kind: 'bar',
        title: 'Signups by plan',
        labels: ['Free', 'Starter', 'Team', 'Enterprise'],
        series: [
          { name: 'This week', values: [42, 18, 9, 2] },
          { name: 'Last week', values: [37, 21, 6, 1] },
        ],
      },
    ],
  },
];

export function Charts() {
  return (
    <div id="charts" class="flex w-full flex-col gap-4">
      <For each={CHART_VIEWS}>{(view) => <Compose view={view} />}</For>
    </div>
  );
}
