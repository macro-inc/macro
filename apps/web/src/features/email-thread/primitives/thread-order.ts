import { usePreference } from '@app/lib/preferences/use-preference';
import {
  type EmailThreadOrder,
  parseEmailThreadOrder,
} from '../core/thread-window';

/**
 * The order open threads list their messages in, chosen in Settings → Email.
 * Like the row style, it is the reader's preference on this device; one
 * module-level signal keeps every open thread in step with the settings page.
 */
const [storedEmailThreadOrder, setStoredEmailThreadOrder] =
  usePreference<string>('macro:pref:email:thread-order', {
    default: 'oldest',
    syncTabs: true,
  });

export const emailThreadOrder = (): EmailThreadOrder =>
  parseEmailThreadOrder(storedEmailThreadOrder());

export function setEmailThreadOrder(order: EmailThreadOrder) {
  setStoredEmailThreadOrder(order);
}
