import { t } from '@app/lib/i18n';
import {
  useComputerOfferQuery,
  useComputersQuery,
  useMacroComputersRollout,
} from '@queries/computers/computers';
import { queryReadyGate } from '@queries/gate';
import type { SubscriptionBilling } from '@service-auth/generated/schemas';
import { Show } from 'solid-js';
import { TeamBillingBreakdown } from '../components/team-billing-breakdown';
import { BillingComputers } from '../computers/views/BillingComputers';

export function ConnectedTeamBillingBreakdown(props: {
  teamId?: string;
  billing: SubscriptionBilling;
}) {
  const flag = useMacroComputersRollout();
  const enabled = () => !flag().loading && flag().enabled && !!props.teamId;
  const computers = useComputersQuery(enabled);
  const offer = useComputerOfferQuery(enabled);
  return (
    <Show
      when={!flag().loading}
      fallback={<p role="status">{t('settingsBilling.loading')}</p>}
    >
      <Show when={flag().enabled} fallback={<BillingComputers />}>
        <TeamBillingBreakdown
          billing={props.billing}
          computers={queryReadyGate(computers) ? computers.data : []}
          offer={queryReadyGate(offer) ? offer.data : undefined}
        />
      </Show>
    </Show>
  );
}
