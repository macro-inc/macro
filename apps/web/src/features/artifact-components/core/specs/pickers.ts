import type { ElementSpec } from '../element-spec';
import type { SkippedComponent } from '../skipped';
import { CALENDAR_SPEC } from './calendar';
import { CHIP_COMBOBOX_SPEC } from './chip-combobox';
import { COLOR_PICKER_SPEC } from './color-picker';
import { DATE_PICKER_SPEC } from './date-picker';
import { FILE_TREE_SPEC } from './file-tree';
import { STEPPER_SPEC } from './stepper';
import { TAB_SELECTOR_SPEC } from './tab-selector';
import { TABS_SPEC } from './tabs';

/** The pickers elements' specs. */
export const PICKERS_SPECS: ElementSpec[] = [
  DATE_PICKER_SPEC,
  CALENDAR_SPEC,
  COLOR_PICKER_SPEC,
  CHIP_COMBOBOX_SPEC,
  TABS_SPEC,
  TAB_SELECTOR_SPEC,
  STEPPER_SPEC,
  FILE_TREE_SPEC,
];

/** Components of this group the bundle leaves out. */
export const PICKERS_SKIPPED: SkippedComponent[] = [];
