import type { EntityData } from '@entity';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import { useIsTeamAdmin } from '@queries/team/teams';
import type { Component, JSX } from 'solid-js';
import type { EntityActionListState } from '../next-soup/actions/entity-action-context';
import { makeHideCompanyAction } from './crm-hide-action';
import {
  mergeActionLabel,
  mergeCandidates,
  openMerge,
  useCanMerge,
  useReturnFocusToRow,
} from './crm-merge';
import { useSetCompanyHiddenMutation } from './record-adapter';

type CrmEntityActionItem = {
  id: string;
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  onClick: () => void | Promise<void>;
};
/** CRM actions contributed to shared entity menus. */
export function createCrmEntityActionItems() {
  const canManage = useIsTeamAdmin();
  const hiddenMutation = useSetCompanyHiddenMutation();
  const hideCompanyAction = makeHideCompanyAction({
    canManage,
    setHidden: (companyId, hidden) =>
      hiddenMutation.mutateAsync({ companyId, hidden }),
  });
  const canMerge = useCanMerge();
  const returnFocusToRow = useReturnFocusToRow();

  return (
    entities: EntityData[],
    soup: EntityActionListState
  ): CrmEntityActionItem[] => {
    // CRM group: Archive / Restore for a single company, Merge for a
    // selection of companies or people.
    const crmItems: CrmEntityActionItem[] = [];

    const hideCompany = hideCompanyAction.menuItem(entities, soup);
    if (hideCompany) crmItems.push(hideCompany);

    const merging = canMerge() ? mergeCandidates(entities) : undefined;
    if (merging) {
      crmItems.push({
        id: `merge-${merging.recordType}`,
        icon: GitMergeIcon,
        label: mergeActionLabel(merging),
        onClick: () =>
          openMerge(merging, {
            onMerged: () => soup.selection.clear(),
            returnFocus: returnFocusToRow(soup, merging),
          }),
      });
    }

    return crmItems;
  };
}
