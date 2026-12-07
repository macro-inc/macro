import { defineCalendar } from './calendar';
import { defineChipCombobox } from './chip-combobox';
import { defineColorPicker } from './color-picker';
import { defineDatePicker } from './date-picker';
import { defineFileTree } from './file-tree';
import { defineStepper } from './stepper';
import { defineTabSelector } from './tab-selector';
import { defineTabs } from './tabs';

/** Defines the pickers elements. */
export function definePickersElements() {
  defineCalendar();
  defineDatePicker();
  defineColorPicker();
  defineChipCombobox();
  defineTabs();
  defineTabSelector();
  defineStepper();
  defineFileTree();
}
