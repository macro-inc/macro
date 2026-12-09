import { lazy } from '@core/util/lazy';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: 'flags',
  title: 'Flags',
  order: 10,
  phone: true,
  component: lazy(() => import('./FlagsTab')),
} satisfies DevtoolsTab;
