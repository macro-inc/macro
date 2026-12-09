import { WASM_SOURCE } from '@app/lib/devtools/wasm';
import { lazy } from '@core/util/lazy';
import type { DevtoolsTab } from '../../core/tab';

export default {
  id: WASM_SOURCE,
  title: 'Engines',
  order: 40,
  component: lazy(() => import('./WasmTab')),
} satisfies DevtoolsTab;
