import {
  type ComputerSetupNotice,
  showComputerSetupNotice,
} from '@app/features/settings/computers/primitives/setup-notice';
import { requestComputerSetup } from '@app/features/settings/computers/primitives/setup-request';
import { globalSplitManager } from '@app/signal/splitLayout';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  openBillingSettings,
  openRuntimesSettings,
} from './notification-navigation';

/**
 * Back into the computer's guided setup on Bring your AI, from wherever the
 * app is: Settings → Machines opens and reopens the setup dialog there.
 */
export function openComputerSetup(computerId: string) {
  requestComputerSetup(computerId);
  const layout = globalSplitManager();
  if (layout) openRuntimesSettings(layout, {});
}

/** Settings → Billing, from wherever the app is: to update a declined card. */
export function openBilling() {
  const layout = globalSplitManager();
  if (layout) openBillingSettings(layout, {});
}

/** A computer setup notification that arrived while the app is open. */
export function showComputerSetupToast(notice: ComputerSetupNotice) {
  // An agent teammate's computer says nothing here: the agent's DM shows its
  // setup until it says hello, and a failure with Retry.
  if (notice.agent) return;
  fireAndForget(
    showComputerSetupNotice(notice, () => openComputerSetup(notice.computerId)),
    'notifications'
  );
}
