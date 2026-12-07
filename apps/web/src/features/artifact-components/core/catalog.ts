import type { ElementSpec } from './element-spec';
import type { SkippedComponent } from './skipped';
import { ACTIONS_SKIPPED, ACTIONS_SPECS } from './specs/actions';
import { BADGE_SPEC } from './specs/badge';
import { BUTTON_SPEC } from './specs/button';
import { DIALOG_SPEC } from './specs/dialog';
import { DISPLAY_SKIPPED, DISPLAY_SPECS } from './specs/display';
import { FIELDS_SKIPPED, FIELDS_SPECS } from './specs/fields';
import { MENU_SPEC } from './specs/menu';
import { PICKERS_SKIPPED, PICKERS_SPECS } from './specs/pickers';
import { SELECT_SPEC } from './specs/select';
import { SWITCH_SPEC } from './specs/switch';
import { TOOLTIP_SPEC } from './specs/tooltip';

/** Every element the bundle defines, in catalog order. */
export const ELEMENT_SPECS: ElementSpec[] = [
  BUTTON_SPEC,
  BADGE_SPEC,
  TOOLTIP_SPEC,
  MENU_SPEC,
  DIALOG_SPEC,
  SELECT_SPEC,
  SWITCH_SPEC,
  ...ACTIONS_SPECS,
  ...DISPLAY_SPECS,
  ...FIELDS_SPECS,
  ...PICKERS_SPECS,
];

/** Shared components the bundle leaves out, with the reason for each. */
export const SKIPPED_COMPONENTS: SkippedComponent[] = [
  ...ACTIONS_SKIPPED,
  ...DISPLAY_SKIPPED,
  ...FIELDS_SKIPPED,
  ...PICKERS_SKIPPED,
];
