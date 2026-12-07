import type { ElementSpec } from '../element-spec';
import type { SkippedComponent } from '../skipped';
import { BUTTON_GROUP_SPEC } from './button-group';
import { CONFIRM_DIALOG_SPEC } from './confirm-dialog';
import { DELETE_DIALOG_SPEC } from './delete-dialog';
import { HOLD_BUTTON_SPEC } from './hold-button';
import { HOVER_CARD_SPEC } from './hover-card';
import { NOTIFICATION_STACK_SPEC } from './notification-stack';
import { PILL_BUTTON_SPEC } from './pill-button';

/** The actions elements' specs. */
export const ACTIONS_SPECS: ElementSpec[] = [
  BUTTON_GROUP_SPEC,
  HOLD_BUTTON_SPEC,
  PILL_BUTTON_SPEC,
  CONFIRM_DIALOG_SPEC,
  DELETE_DIALOG_SPEC,
  HOVER_CARD_SPEC,
  NOTIFICATION_STACK_SPEC,
];

/** Components of this group the bundle leaves out. */
export const ACTIONS_SKIPPED: SkippedComponent[] = [
  {
    component: 'CopyButton',
    reason:
      'Artifact frames deny the clipboard (`allow=""`): `navigator.clipboard.writeText` rejects with NotAllowedError there, so the button could never copy.',
  },
  {
    component: 'ImperativeDialog',
    reason:
      'A script API that opens Solid dialog components from app code; pages get the same dialogs as `macro-dialog`, `macro-confirm-dialog` and `macro-delete-dialog`.',
  },
  {
    component: 'ActionDialogShell',
    reason:
      'The layout inside dialogs (body, header, footer); `macro-dialog`, `macro-confirm-dialog` and `macro-delete-dialog` render it.',
  },
  {
    component: 'CommandMenuPrimitives',
    reason:
      'Parts (a keyboard list controller, shell, search field, rows) for a command palette whose host owns the query, items and selection; there is no standalone control to expose. `macro-menu` and `macro-select` cover choosing from a list.',
  },
  {
    component:
      'Dropdown.Item, Dropdown.Group, Dropdown.GroupLabel, Dropdown.Trigger, Dropdown.Content',
    reason:
      'Internal parts of `macro-menu`, which builds them from `<option>`, `<optgroup>` and `<hr>` children.',
  },
  {
    component:
      'Dropdown.Sub, Dropdown.SubTrigger, Dropdown.SubContent, Dropdown.CheckboxItem, Dropdown.MultiSelectItem, Dropdown.RadioGroup, Dropdown.RadioItem, Dropdown.ItemIndicator, Dropdown.CopyItem, Dropdown.Separator, Dropdown.ItemLabel, Dropdown.ItemDescription, Dropdown.ContentFrame, Dropdown.GroupFrame, Dropdown.ItemFrame',
    reason:
      '`macro-menu` offers plain action items only: no submenus, checkable or radio items, or copy items (the clipboard is denied in artifact frames). Use `macro-select` for one choice.',
  },
  {
    component:
      'Select.Trigger, Select.Value, Select.Icon, Select.Content, Select.Listbox, Select.Item, Select.ItemLabel, Select.ItemIndicator, Select.Section, Select.Label, Select.Description, Select.ErrorMessage',
    reason:
      'Internal parts of `macro-select`, which builds its trigger and list from `<option>` children; it has no sections, visible label or error text of its own.',
  },
  {
    component:
      'Dialog.Title, Dialog.Description, Dialog.CloseButton, MobileDrawer',
    reason:
      'Internal parts of `macro-dialog`. Dialog itself switches to MobileDrawer (a bottom sheet) when `isMobile()` holds, a narrow window on a touch device, so the dialog elements already become sheets on phones; there is no separate drawer element.',
  },
  {
    component: 'Tooltip.Root, Tooltip.Trigger, Tooltip.Portal, Tooltip.Content',
    reason:
      "Internal parts of `macro-tooltip` and of the buttons' `tooltip` attribute.",
  },
];
