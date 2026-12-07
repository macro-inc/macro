import { defineButtonGroup } from './button-group';
import { defineConfirmDialog } from './confirm-dialog';
import { defineDeleteDialog } from './delete-dialog';
import { defineHoldButton } from './hold-button';
import { defineHoverCard } from './hover-card';
import { defineNotificationStack } from './notification-stack';
import { definePillButton } from './pill-button';

/** Defines the actions elements. */
export function defineActionsElements() {
  defineButtonGroup();
  defineHoldButton();
  definePillButton();
  defineConfirmDialog();
  defineDeleteDialog();
  defineHoverCard();
  defineNotificationStack();
}
