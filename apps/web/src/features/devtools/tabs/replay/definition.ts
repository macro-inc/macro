import { lazy } from '@core/util/lazy';
import { REPLAY_SOURCE } from '../../core/replay';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: REPLAY_SOURCE,
  title: 'Replay',
  order: 70,
  component: lazy(() => import('./ReplayTab')),
} satisfies DevtoolsTab;
