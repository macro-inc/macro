import {
  type ComputerSetupNotice,
  showComputerSetupNotice,
} from '@app/features/settings/computers/primitives/setup-notice';
import { requestComputerSetup } from '@app/features/settings/computers/primitives/setup-request';
import { showTeamAgentSetupNotice } from '@app/features/settings/primitives/team-agent-setup-notice';
import { retryTeamAgentComputer } from '@app/features/settings/primitives/team-agent-status';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { toast } from '@core/component/Toast/Toast';
import {
  enableAgentTeammates,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { openTeamAgentDirectMessage } from '@core/util/open-team-agent-direct-message';
import {
  currentQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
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

/**
 * The DM with an agent teammate, from wherever the app is, for `account`:
 * the one signed in when the action was offered.
 */
export async function openAgentDirectMessage(
  agentUserId: string,
  account: QueryAccount | undefined = currentQueryAccount()
) {
  const layout = globalSplitManager();
  if (!layout) return;
  await openTeamAgentDirectMessage(
    agentUserId,
    (content) => {
      layout.openWithSplit(content, { activate: true, referredFrom: null });
    },
    account
  );
}

/** Settings → Billing, from wherever the app is: to update a declined card. */
export function openBilling() {
  const layout = globalSplitManager();
  if (layout) openBillingSettings(layout, {});
}

type SetupAgent = NonNullable<ComputerSetupNotice['agent']>;

/** The failure notice's Retry: the agent's computer, set up again. */
async function retryAgentSetup(computerId: string, agent: SetupAgent) {
  try {
    await retryTeamAgentComputer(computerId);
  } catch {
    toast.failure(t('teamAgents.retryFailed', { name: agent.name }));
  }
}

function showAgentSetupToast(notice: ComputerSetupNotice, agent: SetupAgent) {
  // The notice can outlive a switch to another account in this tab.
  const shownTo = currentQueryAccount();
  showTeamAgentSetupNotice(notice, agent, {
    message: () =>
      fireAndForget(
        openAgentDirectMessage(agent.userId, shownTo),
        'notifications'
      ),
    retry: () =>
      fireAndForget(retryAgentSetup(notice.computerId, agent), 'notifications'),
  });
}

/** A computer setup notification that arrived while the app is open. */
export function showComputerSetupToast(notice: ComputerSetupNotice) {
  const agent = notice.agent;
  if (agent) {
    // An agent teammate's notice says nothing with agent teammates off (or
    // not yet loaded): its computer's own setup is not the person's to finish.
    if (!isFeatureEnabled(enableAgentTeammates)) return;
    showAgentSetupToast(notice, agent);
    return;
  }
  fireAndForget(
    showComputerSetupNotice(notice, () => openComputerSetup(notice.computerId)),
    'notifications'
  );
}
