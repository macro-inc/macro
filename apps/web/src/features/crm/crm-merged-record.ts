import {
  PaneContext,
  useOptionalSplitRouter,
} from '@app/lib/split-router/solid/context';
import { fireAndForget } from '@core/util/fireAndForget';
import { useContext } from 'solid-js';
import type { CrmMergeSurvivor } from './core/record';
import {
  crmRecordClaim,
  crmRecordSearch,
  crmRecordSearchCodec,
} from './crm-route';

/**
 * Leaves a merged company's or contact's page for the record it was merged
 * into. When another split already shows that record, this one steps back
 * (or closes, if it has nowhere to go back to) and that split comes up, as
 * any open of an entity shown elsewhere does, scrolled to the Discussion
 * message the merged page was opened on; otherwise `open` shows it here.
 */
export function useOpenMergedRecord(
  open: (survivor: CrmMergeSurvivor) => void,
  commentId?: () => string | undefined
) {
  const router = useOptionalSplitRouter();
  const scope = useContext(PaneContext);
  return (survivor: CrmMergeSurvivor) => {
    const pane = scope?.pane();
    const claim = crmRecordClaim({
      recordType: survivor.type,
      recordId: survivor.id,
    });
    const holder =
      router && pane
        ? router.claims.holderOf(`${claim.namespace}:${claim.id}`, pane)
        : undefined;
    if (!router || !pane || !holder) return open(survivor);
    const message = commentId?.();
    const leave = async () => {
      // Its record page scrolls to the message for each new seek.
      if (message && holder.pane)
        await router.updateSearch(
          holder.pane,
          crmRecordSearch.namespace,
          crmRecordSearchCodec.serialize({
            commentId: message,
            seek: crypto.randomUUID(),
          }),
          { history: 'replace' }
        );
      if (router.canGo(pane, -1)) await router.navigatePane(pane, -1);
      else await router.close(pane);
      holder.activate();
    };
    fireAndForget(leave(), 'crm');
  };
}
