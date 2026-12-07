import type { ElementSpec } from '../element-spec';
import type { SkippedComponent } from '../skipped';
import { API_KEY_INPUT_SPEC } from './api-key-input';
import { CHECKBOX_SPEC } from './checkbox';
import { INPUT_SPEC } from './input';
import { INPUT_GROUP_SPEC } from './input-group';
import { NUMBER_UNIT_INPUT_SPEC } from './number-unit-input';
import { RADIO_GROUP_SPEC } from './radio-group';
import { SECRET_INPUT_SPEC } from './secret-input';
import { SLIDER_SPEC } from './slider';
import { TEXT_FIELD_SPEC } from './text-field';

/** The fields elements' specs. */
export const FIELDS_SPECS: ElementSpec[] = [
  INPUT_SPEC,
  TEXT_FIELD_SPEC,
  INPUT_GROUP_SPEC,
  SECRET_INPUT_SPEC,
  API_KEY_INPUT_SPEC,
  CHECKBOX_SPEC,
  RADIO_GROUP_SPEC,
  SLIDER_SPEC,
  NUMBER_UNIT_INPUT_SPEC,
];

/** Components of this group the bundle leaves out. */
export const FIELDS_SKIPPED: SkippedComponent[] = [
  {
    component: 'ChatInput',
    reason:
      "Grid slots of the app's chat composer (editor, left and right actions); it holds no input of its own.",
  },
  {
    component: 'CollapsedInput',
    reason:
      "A one-line stand-in for the app's composer that opens and focuses the real editor; it has no input of its own.",
  },
  {
    component: 'ComposerSurface',
    reason:
      "The app composer's glass frame only; with no composer to hold it is a styled box.",
  },
  {
    component: 'EntityComposer',
    reason:
      "Layout slots for the app's task and project composers inside their split or popover host.",
  },
  {
    component: 'SendButton',
    reason:
      "The composer's send arrow; outside a composer use `<macro-button>`.",
  },
  {
    component: 'UserMessageBubble',
    reason:
      "A chat transcript bubble that reads the app's theme signal; it belongs to the app's chat, not a page.",
  },
];
