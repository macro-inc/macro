import type { ElementSpec } from '../element-spec';
import type { SkippedComponent } from '../skipped';
import { AVATAR_GROUP_SPEC, AVATAR_SPEC } from './avatar';
import { CARD_SPEC } from './card';
import { COLLAPSE_SPEC } from './collapse';
import { EMPTY_STATE_SPEC } from './empty-state';
import { HOTKEY_SPEC } from './hotkey';
import { INVERT_SPEC } from './invert';
import { ITEM_SPEC } from './item';
import { PANEL_SPEC } from './panel';
import { PROGRESS_PILL_SPEC, PROGRESS_RING_SPEC } from './progress';
import { SCROLL_SPEC } from './scroll';
import {
  SIDE_NAV_GROUP_SPEC,
  SIDE_NAV_ITEM_SPEC,
  SIDE_NAV_SPEC,
} from './side-nav';
import { SPINNER_SPEC } from './spinner';
import { TAG_DOT_SPEC } from './tag-dot';
import { TOOLBAR_SPEC } from './toolbar';

/** The display elements' specs. */
export const DISPLAY_SPECS: ElementSpec[] = [
  AVATAR_SPEC,
  AVATAR_GROUP_SPEC,
  CARD_SPEC,
  ITEM_SPEC,
  PANEL_SPEC,
  EMPTY_STATE_SPEC,
  SPINNER_SPEC,
  PROGRESS_PILL_SPEC,
  PROGRESS_RING_SPEC,
  TAG_DOT_SPEC,
  HOTKEY_SPEC,
  COLLAPSE_SPEC,
  SCROLL_SPEC,
  TOOLBAR_SPEC,
  SIDE_NAV_SPEC,
  SIDE_NAV_GROUP_SPEC,
  SIDE_NAV_ITEM_SPEC,
  INVERT_SPEC,
];

/** Components of this group the bundle leaves out. */
export const DISPLAY_SKIPPED: SkippedComponent[] = [
  {
    component: 'Layer',
    reason:
      "Only sets the surface depth Macro's own components read; each element already picks its surface, and a page paints with `var(--color-panel)` and friends.",
  },
  {
    component: 'Surface',
    reason:
      'A bordered box on the surface color; covered by `macro-card` (`filled`) and `macro-panel`.',
  },
  {
    component: 'LogoProgress',
    reason:
      "Macro's logo filling up, with no accessible name; use `macro-progress-ring` or `macro-progress-pill`.",
  },
  {
    component: 'NavRow',
    reason:
      'The row style under `SideNav.Item` and the app sidebar; covered by `macro-side-nav-item`.',
  },
  {
    component: 'Pager',
    reason:
      'A headless controller (`createPager`) for swiping between app views, driven by JavaScript page ids and callbacks; no markup contract.',
  },
  {
    component: 'SnapPager',
    reason:
      "The calendar's infinite seven-page snap track, driven by a JavaScript controller and a render function per page; no markup contract.",
  },
  {
    component: 'Tour',
    reason:
      "Points steps at targets registered with the app's tour-target registry and stores progress in the app; a page cannot register targets.",
  },
  {
    component: 'FilteredHiddenBanner',
    reason:
      'The app\'s list-filter notice with fixed copy ("Some items are hidden by filters"); a page writes its own line and a `macro-button`.',
  },
  {
    component: 'MultiSelectItemContent',
    reason:
      'The checkbox and "Only" button inside multiselect menu rows; internal to the menus.',
  },
];
