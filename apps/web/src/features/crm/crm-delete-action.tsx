import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import type { EntityActionListState } from '../next-soup/actions/entity-action-context';
import { restoreSoupFocus } from '../next-soup/utils';
import type { MailboxRemovalSource } from './context/crm-sources';
import type { DeletedRecords, TrashRecord } from './core/mailbox-removal';
import { rowOutside } from './crm-hide-action';
import { confirmRecordDeletion } from './views/record-deletion';

type MakeRecordDeleteOptions = {
  shown: () => boolean;
  canDelete: () => boolean;
  source: Pick<MailboxRemovalSource, 'previewDeletion' | 'deleteRecords'>;
  feedback: { success(message: string): void; failure(message: string): void };
  /** Leaves the pages that show what a deletion took. */
  leaveDeleted(deleted: DeletedRecords): Promise<void>;
};

const recordOf = (entity: EntityData): TrashRecord | undefined => {
  if (entity.type === 'crm_company') return { type: 'company', id: entity.id };
  if (entity.type === 'crm_contact') return { type: 'contact', id: entity.id };
  return undefined;
};

/**
 * The row menus' and the selection's Delete, for any companies and people,
 * archived or not, shown to the roles the team's CRM settings let delete.
 */
export const makeRecordDeleteAction = (options: MakeRecordDeleteOptions) => {
  let pending = false;

  const deleteWithSoup = async (
    entities: EntityData[],
    records: TrashRecord[],
    soup: EntityActionListState
  ) => {
    if (pending) return;
    pending = true;
    try {
      const ids = new Set(records.map((record) => record.id));
      const anchor =
        records.length === 1
          ? records[0].id
          : (soup.focus.id() ?? records[0].id);
      // Rows leave the list once it reads again, so note where focus goes first.
      const nextRow = rowOutside(soup, ids);
      const only = entities.length === 1 ? entities[0] : undefined;
      const done = await confirmRecordDeletion(
        options.source,
        { records, name: only?.name || undefined },
        options.feedback,
        options.leaveDeleted
      );
      const restoreFocus = soup.restoreFocus ?? restoreSoupFocus;
      if (!done) {
        soup.focus.set(anchor);
        await restoreFocus(anchor);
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
   * Opens the confirmation and returns, so a phone's actions sheet closes
   * under it instead of taking the first tap on the confirmation.
   */
  const menuItems = (entities: EntityData[], soup: EntityActionListState) => {
    if (!options.shown() || !options.canDelete() || entities.length === 0)
      return [];
    const records = entities.flatMap((entity) => {
      const record = recordOf(entity);
      return record ? [record] : [];
    });
    if (records.length !== entities.length) return [];
    return [
      {
        id: 'delete-crm-records',
        icon: TrashIcon,
        label: t('viewMenus.crmDelete'),
        onClick: () =>
          fireAndForget(
            deleteWithSoup(entities, records, soup),
            'crm.delete_records'
          ),
      },
    ];
  };

  return { menuItems };
};
