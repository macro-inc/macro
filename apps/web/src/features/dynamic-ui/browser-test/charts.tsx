import { For } from 'solid-js';
import { Compose } from '../render';
import type { View } from '../view';

/** Made-up numbers, as an agent would present them after counting. */
function calendarDays(count: number, first: Date): string[] {
  return Array.from({ length: count }, (_, index) => {
    const day = new Date(first);
    day.setDate(first.getDate() + index);
    const month = String(day.getMonth() + 1).padStart(2, '0');
    const date = String(day.getDate()).padStart(2, '0');
    return `${day.getFullYear()}-${month}-${date}`;
  });
}
const DAYS = calendarDays(14, new Date(2026, 10, 7));
/** A month of five sources: too many columns for each to be a bar on a phone. */
const MONTH = calendarDays(30, new Date(2026, 9, 30));
const SOURCES = ['Search', 'Social', 'Referral', 'Email', 'Direct'];
const TRIALS = [3, 5, 4, 8, 6, 2, 1, 7, 9, 6, 5, 8, 4, 6];
const PAID = [1, 1, 0, 2, 2, 0, 0, 3, 2, 1, 2, 3, 1, 2];

export const CHART_VIEWS: View[] = [
  {
    widgets: [
      {
        type: 'md',
        markdown: '**74 trials** started in the last two weeks.',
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
  {
    widgets: [
      {
        type: 'chart',
        kind: 'bar',
        title: 'Trial starts by source',
        labels: MONTH,
        series: SOURCES.map((name, source) => ({
          name,
          values: MONTH.map((_, day) => 1 + ((day * 3 + source) % 7)),
        })),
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
