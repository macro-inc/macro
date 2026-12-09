import { lazy } from '@core/util/lazy';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: 'logs',
  title: 'Logs',
  order: 20,
  phone: true,
  component: lazy(() => import('./LogsTab')),
} satisfies DevtoolsTab;
