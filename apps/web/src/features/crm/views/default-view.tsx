import { usePending } from '@app/observability/flow';
import { useCrmContext } from '../context/crm-context';
import type { CrmViewConfig } from '../core/saved-view';
import { createDefaultCrmView } from '../primitives/default-view';
import { useApplyCrmView } from './apply-view';
import { usePersonalCrmViews, useTeamCrmViews } from './use-crm';

/**
 * Applies the default saved view (personal wins over team) once its queries
 * settle. Mounted only on a fresh Customers entry — never for restored
 * (back/forward) entries or `?crmView=` share links, which carry their own
 * state. One-shot: later refetches never re-apply, so a default set while
 * the view is open doesn't yank the user's state out from under them.
 */
export function CrmDefaultViewLoader(props: {
  withReplaceHistory(apply: () => void): void;
}) {
  const personal = usePersonalCrmViews();
  const team = useTeamCrmViews();
  const applyView = useApplyCrmView();
  const { accessState } = useCrmContext();
  usePending('crm.personal-views', personal.isLoading);
  usePending('crm.team-views', team.isLoading);

  createDefaultCrmView({
    accessPending: () => accessState() === 'pending',
    personalLoading: personal.isLoading,
    teamLoading: team.isLoading,
    personal: () => personal.defaultView()?.config,
    team: () => team.defaultView()?.config as CrmViewConfig | undefined,
    // Without CRM access Customers shows the member's pipelines, which a default view would leave.
    apply: (config) => {
      if (accessState() !== 'denied')
        props.withReplaceHistory(() => applyView(config));
    },
  });

  return null;
}
