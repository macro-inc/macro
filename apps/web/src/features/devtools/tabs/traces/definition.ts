import { lazy } from '@core/util/lazy';
import type { DevtoolsTab } from '../../core/tab';
import { TRACES_SOURCE } from '../../core/traces';

export default {
  id: TRACES_SOURCE,
  title: 'Traces',
  order: 25,
  component: lazy(() => import('./TracesTab')),
} satisfies DevtoolsTab;
