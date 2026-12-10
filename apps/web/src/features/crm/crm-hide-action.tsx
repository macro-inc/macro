import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import type { EntityData } from '@entity';
import ArchiveIcon from '@icon/system/regular/archive.svg';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import { confirmDialog } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { EntityActionListState } from '../next-soup/actions/entity-action-context';
import { restoreSoupFocus } from '../next-soup/utils';

type MakeHideCompanyOptions = {
  canManage: () => boolean;
  setHidden: (companyId: string, hidden: boolean) => Promise<unknown>;
};

export const makeHideCompanyAction = (options: MakeHideCompanyOptions) => {
  const { setHidden } = options;

  let pending = false;
  const canExecute = (entity: EntityData): boolean =>
    entity.type === 'crm_company' && options.canManage();

  const executeWithSoup = async (
    entities: EntityData[],
    soup: EntityActionListState
  ) => {
    const entity = entities[0];
    if (entity?.type !== 'crm_company' || !options.canManage() || pending)
      return;
    pending = true;
    try {
      const hidden = entity.hidden;
      const name = entity.name;
      const [failed, setFailed] = createSignal(false);
      let nextRow: { id: string } | undefined;
      let saved = false;

      await confirmDialog(
        () => ({
          title: hidden
            ? t('crmRecord.restoreCompanyTitle')
            : t('crmRecord.archiveCompanyTitle'),
          confirmLabel: hidden
            ? t('crmRecord.restore')
            : t('crmRecord.archive'),
          body: (
            <>
              {hidden
                ? t('crmRecord.restoreCompanyBody', { name })
                : t('crmRecord.archiveCompanyBody', { name })}
              <Show when={failed()}>
                <p role="alert" class="mt-3 text-failure">
                  {t('crmRecord.visibilitySaveFailed')}
                </p>
              </Show>
            </>
          ),
        }),
        {
          save: async () => {
            if (!options.canManage()) return true;
            setFailed(false);
            // The row leaves or joins the selected view once soup
            // refetches, so move focus to a neighbour first — same as delete.
            const currentIndex = soup.focus.index();
            nextRow =
              soup.items.at(currentIndex + 1) ??
              soup.items.at(currentIndex - 1);
            const result = await catchToResult(() =>
              setHidden(entity.id, !hidden)
            );
            setFailed(result.isErr());
            saved = result.isOk();
            return saved;
          },
        }
      );
      const restoreFocus = soup.restoreFocus ?? restoreSoupFocus;
      if (!saved) {
        soup.focus.set(entity.id);
        await restoreFocus(entity.id);
        return;
      }

      soup.selection.clear();
      if (nextRow) soup.focus.set(nextRow.id);
      await restoreFocus(nextRow?.id);
    } finally {
      pending = false;
    }
  };

  /**
   * The row menus' Archive or Restore of one company. It opens the
   * confirmation and returns, so a phone's actions sheet closes under it
   * instead of taking the first tap on the confirmation.
   */
  const menuItem = (entities: EntityData[], soup: EntityActionListState) => {
    const entity = entities.length === 1 ? entities[0] : undefined;
    if (entity?.type !== 'crm_company' || !canExecute(entity)) return;
    return {
      id: 'hide-company',
      icon: entity.hidden ? ArrowCounterClockwiseIcon : ArchiveIcon,
      label: entity.hidden
        ? t('viewMenus.crmRestore')
        : t('viewMenus.crmArchive'),
      onClick: () =>
        fireAndForget(executeWithSoup(entities, soup), 'crm.hide_company'),
    };
  };

  return { canExecute, executeWithSoup, menuItem };
};
