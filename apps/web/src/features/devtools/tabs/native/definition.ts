import { NATIVE_SOURCE } from '@app/lib/devtools/tauri-ipc-tap';
import { lazy } from '@core/util/lazy';
import { isTauri } from '@core/util/platform';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: NATIVE_SOURCE,
  title: 'Native',
  order: 50,
  phone: true,
  available: () => isTauri(),
  component: lazy(() => import('./NativeTab')),
} satisfies DevtoolsTab;
