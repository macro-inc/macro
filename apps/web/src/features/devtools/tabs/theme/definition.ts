import { lazy } from '@core/util/lazy';
import type { DevtoolsTab } from '../../core/tab';
import { THEME_SOURCE } from '../../core/theme';

export default {
  id: THEME_SOURCE,
  title: 'Theme',
  order: 15,
  phone: true,
  component: lazy(() => import('./ThemeTab')),
} satisfies DevtoolsTab;
