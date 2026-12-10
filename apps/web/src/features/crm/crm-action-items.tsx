import { t } from '@app/lib/i18n';
import { isMobile } from '@core/mobile/isMobile';
import type { EntityData } from '@entity';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import SelectionIcon from '@icon/system/regular/selection.svg';
import { useIsTeamAdmin } from '@queries/team/teams';
import { Button } from '@ui';
import { type Component, For, type JSX } from 'solid-js';
import type { EntityActionListState } from '../next-soup/actions/entity-action-context';
import { useMaybeSoup } from '../next-soup/soup-context';
import { makeRecordVisibilityAction } from './crm-hide-action';
import {
  mergeActionLabel,
  mergeCandidates,
  openMerge,
  useCanMerge,
  useReturnFocusToRow,
} from './crm-merge';
import {
  useContactArchivedWithCompany,
  useSetCompanyHiddenMutation,
  useSetContactHiddenMutation,
} from './record-adapter';

type CrmEntityActionItem = {
  id: string;
  label: string;
  icon: Component<JSX.SvgSVGAttributes<SVGSVGElement>>;
  onClick: () => void | Promise<void>;
};

function useRecordVisibilityAction() {
  const canManage = useIsTeamAdmin();
  const companyMutation = useSetCompanyHiddenMutation();
  const contactMutation = useSetContactHiddenMutation();
  const archivedWithCompany = useContactArchivedWithCompany();
  return makeRecordVisibilityAction({
    canManage,
    setCompanyHidden: (companyId, hidden) =>
      companyMutation.mutateAsync({ companyId, hidden }),
    setContactHidden: (contactId, hidden) =>
      contactMutation.mutateAsync({ contactId, hidden }),
    archivedWithCompany,
  });
}

const isCrmRecord = (entity: EntityData) =>
  entity.type === 'crm_company' || entity.type === 'crm_contact';

/** CRM actions contributed to shared entity menus. */
export function createCrmEntityActionItems() {
  const canManage = useIsTeamAdmin();
  const visibility = useRecordVisibilityAction();
  const canMerge = useCanMerge();
  const returnFocusToRow = useReturnFocusToRow();

  return (
    entities: EntityData[],
    soup: EntityActionListState
  ): CrmEntityActionItem[] => {
    // CRM group: Select on a phone, Archive / Restore and Merge for one
    // record or a selection of companies or people.
    const crmItems: CrmEntityActionItem[] = [];

    // A phone has no checkboxes or modifier clicks: its row sheet starts
    // the selection, and taps then add or remove rows.
    const only = entities.length === 1 ? entities[0] : undefined;
    const select = soup.selection.select;
    if (isMobile() && canManage() && only && isCrmRecord(only) && select) {
      crmItems.push({
        id: 'select',
        icon: SelectionIcon,
        label: t('crm.select'),
        onClick: () => select(only),
      });
    }

    crmItems.push(...visibility.menuItems(entities, soup));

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

/** The selection toolbar's Archive and Restore, for companies or people. */
export function CrmVisibilitySelectionButtons(props: {
  selected: EntityData[];
}) {
  const soup = useMaybeSoup();
  const visibility = useRecordVisibilityAction();
  const items = () => (soup ? visibility.menuItems(props.selected, soup) : []);
  return (
    <For each={items()}>
      {(item) => (
        <Button
          variant="secondary"
          class="p-1 px-2 bg-surface"
          onClick={item.onClick}
        >
          <item.icon class="size-4" />
          {item.label}
        </Button>
      )}
    </For>
  );
}
