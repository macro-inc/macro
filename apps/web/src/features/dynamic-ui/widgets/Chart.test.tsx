import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';

// PostHog has not answered yet: the flag reads as loading.
vi.mock('@app/lib/analytics/posthog', () => ({
  useOptionalPosthog: () => ({ flagsLoaded: () => false }),
  useFeatureFlag: () => () => ({
    enabled: false,
    loading: true,
    payload: undefined,
  }),
}));

import { Chart } from './Chart';

afterEach(cleanup);

// The test DOM has no layout, so nothing resizes.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

it('draws a chart while the flags are still loading', () => {
  const view = render(() => (
    <Chart
      type="chart"
      kind="bar"
      title="Trial starts per day"
      labels={['North', 'South']}
      series={[{ name: 'Trials', values: [4, 7] }]}
    />
  ));
  expect(view.getByText('Trial starts per day')).toBeTruthy();
  expect(
    view.getByRole('img', { name: 'Trial starts per day. Bar chart.' })
  ).toBeTruthy();
});
