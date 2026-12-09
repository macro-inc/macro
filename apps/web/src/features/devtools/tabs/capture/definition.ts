import { lazy } from '@core/util/lazy';
import { CAPTURE_SOURCE } from '../../core/capture';
import type { DevtoolsTab } from '../../core/tab';
import { RecordingMark } from './RecordingMark';

export default {
  id: CAPTURE_SOURCE,
  title: 'Capture',
  order: 60,
  component: lazy(() => import('./CaptureTab')),
  mark: RecordingMark,
} satisfies DevtoolsTab;
