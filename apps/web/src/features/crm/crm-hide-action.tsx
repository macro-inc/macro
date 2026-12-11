import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import type { CrmCompanyEntity, CrmContactEntity, EntityData } from '@entity';
import ArchiveIcon from '@icon/system/regular/archive.svg';
import ArrowCounterClockwiseIcon from '@icon/system/regular/arrow-counter-clockwise.svg';
import { confirmDialog } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { EntityActionListState } from '../next-soup/actions/entity-action-context';
import { restoreSoupFocus } from '../next-soup/utils';
import { runConcurrently } from './core/run-concurrently';

type VisibilityRecord = CrmCompanyEntity | CrmContactEntity;
type VisibilityKind = 'company' | 'contact';

/**
 * Writes in flight at once. The server runs a team's archives and restores
 * one at a time under its email-privacy lock, so a second one only overlaps
 * the reads around it; more would hold connections waiting on the lock.
 */
const VISIBILITY_CONCURRENCY = 2;

type MakeRecordVisibilityOptions = {
  canManage: () => boolean;
  setCompanyHidden: (companyId: string, hidden: boolean) => Promise<unknown>;
  setContactHidden: (contactId: string, hidden: boolean) => Promise<unknown>;
  /**
   * Whether a person is archived with their company, which a restore of the
   * person alone leaves archived.
   */
  archivedWithCompany: (contactId: string) => Promise<boolean>;
};

const kindOf = (entity: EntityData | undefined): VisibilityKind | undefined => {
  if (entity?.type === 'crm_company') return 'company';
  if (entity?.type === 'crm_contact') return 'contact';
  return undefined;
};

/**
 * A selection of only companies or only people, split into the records
 * Archive and Restore act on; none for any other selection.
 */
function visibilitySelection(entities: EntityData[]) {
  const kind = kindOf(entities[0]);
  if (!kind) return;
  const records = entities.filter(
    (entity): entity is VisibilityRecord => kindOf(entity) === kind
  );
  if (records.length !== entities.length) return;
  return {
    kind,
    visible: records.filter((record) => !record.hidden),
    archived: records.filter((record) => record.hidden),
  };
}

function confirmationTitle(
  kind: VisibilityKind,
  hidden: boolean,
  count: number
) {
  if (count === 1) {
    if (kind === 'company')
      return hidden
        ? t('crmRecord.archiveCompanyTitle')
        : t('crmRecord.restoreCompanyTitle');
    return hidden
      ? t('crmRecord.archiveContactTitle')
      : t('crmRecord.restoreContactTitle');
  }
  if (kind === 'company')
    return hidden
      ? t('crmRecord.archiveCompaniesTitle', { count })
      : t('crmRecord.restoreCompaniesTitle', { count });
  return hidden
    ? t('crmRecord.archivePeopleTitle', { count })
    : t('crmRecord.restorePeopleTitle', { count });
}

function confirmationBody(
  kind: VisibilityKind,
  hidden: boolean,
  records: VisibilityRecord[]
) {
  const only = records.length === 1 ? records[0] : undefined;
  if (only) {
    const name = only.name;
    if (kind === 'company')
      return hidden
        ? t('crmRecord.archiveCompanyBody', { name })
        : t('crmRecord.restoreCompanyBody', { name });
    return hidden
      ? t('crmRecord.archiveContactBody', { name })
      : t('crmRecord.restoreContactBody', { name });
  }
  if (kind === 'company')
    return hidden
      ? t('crmRecord.archiveCompaniesBody')
      : t('crmRecord.restoreCompaniesBody');
  return hidden
    ? t('crmRecord.archivePeopleBody')
    : t('crmRecord.restorePeopleBody');
}

/**
 * The row the list moves to when the changed records leave it: the focused
 * row when it isn't one of them, else the nearest one after it, then before.
 */
export function rowOutside(
  soup: EntityActionListState,
  ids: ReadonlySet<string>
) {
  const index = soup.focus.index();
  if (index < 0) return;
  const outside = (at: number) => {
    const row = soup.items.at(at);
    if (!row || row.getIsGrouped() || row.getIsLoadMore()) return;
    return ids.has(row.original.id) ? undefined : row;
  };

  const focused = outside(index);
  if (focused) return focused;
  for (let at = index + 1; at < soup.items.count(); at++) {
    const row = outside(at);
    if (row) return row;
  }
  for (let at = index - 1; at >= 0; at--) {
    const row = outside(at);
    if (row) return row;
  }
  return undefined;
}

export const makeRecordVisibilityAction = (
  options: MakeRecordVisibilityOptions
) => {
  let pending = false;

  const write = async (record: VisibilityRecord, hidden: boolean) => {
    if (record.type === 'crm_company') {
      await options.setCompanyHidden(record.id, hidden);
      return 'changed' as const;
    }
    if (!hidden && (await options.archivedWithCompany(record.id)))
      return 'with-company' as const;
    await options.setContactHidden(record.id, hidden);
    return 'changed' as const;
  };

  /**
   * One confirmation archives or restores every record, a few at a time. A
   * write that fails keeps the confirmation open on the records left to try;
   * a person archived with their company is left for the company's restore.
   */
  const changeWithSoup = async (
    kind: VisibilityKind,
    records: VisibilityRecord[],
    hidden: boolean,
    soup: EntityActionListState
  ) => {
    if (records.length === 0 || !options.canManage() || pending) return;
    pending = true;
    try {
      const ids = new Set(records.map((record) => record.id));
      const anchor =
        records.length === 1
          ? records[0].id
          : (soup.focus.id() ?? records[0].id);
      const [remaining, setRemaining] = createSignal(records);
      const [failed, setFailed] = createSignal(0);
      const changed = new Set<string>();
      let withCompany = 0;
      let nextRow: { id: string } | undefined;

      await confirmDialog(
        () => ({
          title: confirmationTitle(kind, hidden, remaining().length),
          confirmLabel: hidden
            ? t('crmRecord.archive')
            : t('crmRecord.restore'),
          body: (
            <>
              {confirmationBody(kind, hidden, remaining())}
              <Show when={failed() > 0}>
                <p role="alert" class="mt-3 text-failure">
                  {records.length === 1
                    ? t('crmRecord.visibilitySaveFailed')
                    : t('crmRecord.visibilityRecordsFailed', {
                        count: failed(),
                      })}
                </p>
              </Show>
            </>
          ),
        }),
        {
          save: async () => {
            if (!options.canManage()) return true;
            setFailed(0);
            // Rows leave or join the selected view once soup refetches,
            // so note where focus goes first — same as delete.
            nextRow = rowOutside(soup, ids);
            const refused = new Set<string>();
            await runConcurrently(
              remaining(),
              VISIBILITY_CONCURRENCY,
              async (record) => {
                const result = await catchToResult(() => write(record, hidden));
                if (result.isErr()) refused.add(record.id);
                else if (result.value === 'with-company') withCompany++;
                else changed.add(record.id);
              }
            );
            if (refused.size === 0) return true;
            setRemaining((list) =>
              list.filter((record) => refused.has(record.id))
            );
            setFailed(refused.size);
            return false;
          },
        }
      );

      if (withCompany > 0)
        toast.alert(
          t('crmRecord.restoreWithCompanyCount', { count: withCompany })
        );

      const restoreFocus = soup.restoreFocus ?? restoreSoupFocus;
      if (changed.size === 0) {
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
   * The row menus' and the selection's Archive and Restore: Archive for the
   * selected records that show, Restore for the archived ones. Each opens
   * the confirmation and returns, so a phone's actions sheet closes under
   * it instead of taking the first tap on the confirmation.
   */
  const menuItems = (entities: EntityData[], soup: EntityActionListState) => {
    if (!options.canManage()) return [];
    const selection = visibilitySelection(entities);
    if (!selection) return [];
    const { kind, visible, archived } = selection;
    const items = [];
    if (visible.length > 0)
      items.push({
        id: `archive-${kind}`,
        icon: ArchiveIcon,
        label: t('viewMenus.crmArchive'),
        onClick: () =>
          fireAndForget(
            changeWithSoup(kind, visible, true, soup),
            'crm.archive_records'
          ),
      });
    if (archived.length > 0)
      items.push({
        id: `restore-${kind}`,
        icon: ArrowCounterClockwiseIcon,
        label: t('viewMenus.crmRestore'),
        onClick: () =>
          fireAndForget(
            changeWithSoup(kind, archived, false, soup),
            'crm.restore_records'
          ),
      });
    return items;
  };

  return { menuItems };
};
