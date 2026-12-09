import { lazy } from '@core/util/lazy';
import { CACHE_SOURCE } from '@graphql-cache/host/devtools-host';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: CACHE_SOURCE,
  title: 'Cache',
  order: 30,
  component: lazy(() => import('./CacheTab')),
} satisfies DevtoolsTab;
