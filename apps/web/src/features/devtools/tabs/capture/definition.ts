import { lazy } from '@core/util/lazy';
import { CAPTURE_SOURCE } from '../../core/capture';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: CAPTURE_SOURCE,
  title: 'Capture',
  order: 60,
  component: lazy(() => import('./CaptureTab')),
} satisfies DevtoolsTab;
