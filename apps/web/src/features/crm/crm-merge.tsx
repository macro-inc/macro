import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { enableCrmMerge } from '@core/constant/featureFlags';
import { isMobile } from '@core/mobile/isMobile';
import { useFocusLock } from '@core/util/createControlledOpenSignal';
import type { EntityData } from '@entity';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import { useIsTeamAdmin } from '@queries/team/teams';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import { Button } from '@ui';
import { createSignal, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { useMaybeSoup } from '../next-soup/soup-context';
import {
  MAX_MERGE_SOURCES,
  type MergeCandidate,
  type MergeRecordType,
  type MergeSelection,
} from './core/merge';

type TypedCandidate = MergeCandidate & { recordType: MergeRecordType };

function candidate(entity: EntityData): TypedCandidate | undefined {
  if (entity.type === 'crm_company' && !entity.hidden)
    return {
      recordType: 'company',
      id: entity.id,
      name: entity.name,
      identifiers: entity.domains.map((domain) => domain.domain),
    };
  if (entity.type === 'crm_contact' && !entity.hidden)
    return {
      recordType: 'contact',
      id: entity.id,
      name: entity.name,
      identifiers: entity.email ? [entity.email] : [],
      company: entity.companyName ?? null,
    };
  return undefined;
}

/**
 * The records of `entities` a merge can take: all live companies or all live
 * people, at most eleven; otherwise none.
 */
export function mergeCandidates(
  entities: EntityData[]
): MergeSelection | undefined {
  const found = entities.map(candidate);
  const recordType = found[0]?.recordType;
  const records = found.filter(
    (record): record is TypedCandidate => record?.recordType === recordType
  );
  if (
    recordType === undefined ||
    records.length !== entities.length ||
    records.length > MAX_MERGE_SOURCES + 1
  )
    return undefined;
  return {
    recordType,
    records: records.map(({ recordType: _, ...record }) => record),
  };
}

/** A row menu's merge item: "Merge with…" for one record. */
export function mergeActionLabel(selection: MergeSelection): string {
  if (selection.records.length < 2) return t('crm.mergeWith');
  return match(selection.recordType)
    .with('company', () => t('crm.mergeCompanies'))
    .with('contact', () => t('crm.mergePeople'))
    .exhaustive();
}

/** A list a merge returns focus to: its rows by record ID and its focus. */
type MergeList = {
  items: { get(id: string): unknown };
  focus: { id(): string | undefined; set(id: string): void };
};

/**
 * Notes the row a merge opens from (the list's focused row, where a right
 * click or the keyboard left it) and, once the dialog closes, puts the list's
 * focus on the row of the record that stays, else on that row, with the
 * keyboard on the list's split, as the list's own search hands it back.
 */
export function useReturnFocusToRow() {
  const panel = useSplitPanel();
  return (list: MergeList, selection: MergeSelection) => {
    const focused = list.focus.id();
    const openedFrom =
      selection.records.find((record) => record.id === focused)?.id ??
      selection.records[0]?.id;
    return (keptId: string | undefined) => {
      const row = [keptId, openedFrom].find(
        (id): id is string => !!id && !!list.items.get(id)
      );
      if (row) list.focus.set(row);
      panel?.panelRef()?.focus({ preventScroll: true });
    };
  };
}

/**
 * Puts focus back on the control that opened a merge when it closes without
 * one and the control is still there; a merge, or a control gone, hands focus
 * to `otherwise`.
 */
export function returnFocusToOpener(
  opener: HTMLElement,
  otherwise?: (keptId: string | undefined) => void
) {
  return (keptId: string | undefined) => {
    if (keptId === undefined && opener.isConnected) {
      opener.focus();
      return;
    }
    otherwise?.(keptId);
  };
}

/** Whether this admin may merge records: the rollout flag and their role. */
export function useCanMerge() {
  const flag = useFeatureFlag(enableCrmMerge);
  const admin = useIsTeamAdmin();
  return () => flag().enabled && admin();
}

type MergeOpenOptions = {
  onMerged?: () => void;
  /** Puts focus back once the dialog closes, with the record kept if merged. */
  returnFocus?: (keptId: string | undefined) => void;
};

type MergeRequest = MergeSelection & MergeOpenOptions;

// Menus and toolbars hand the merge to the one dialog the app layout mounts,
// where the app's CRM wiring is available, as the CRM create dialogs do.
const [mergeRequest, setMergeRequest] = createSignal<MergeRequest>();
const [mergeOpen, setMergeOpen] = createSignal(false);
let mergeLock: ReturnType<typeof useFocusLock> | undefined;
const lock = () => {
  mergeLock ??= useFocusLock('crm-merge');
  return mergeLock;
};

/** The merge the layout's dialog shows; it stays set while the dialog closes. */
export const recordMerge = {
  request: mergeRequest,
  open: mergeOpen,
  close() {
    // An opener that puts focus back does so once the dialog has gone; the
    // lock's own return would land on the menu item or button that opened it.
    lock().release(!(mergeRequest()?.returnFocus && !isMobile()));
    setMergeOpen(false);
  },
};

/** Opens a merge of the selected records; one starts by picking the others. */
export function openMerge(
  selection: MergeSelection,
  options: MergeOpenOptions = {}
) {
  if (!crmAccessAllowed()) return;
  lock().acquire();
  setMergeRequest({ ...selection, ...options });
  setMergeOpen(true);
}

/** The selection toolbar's Merge, for two or more companies or people. */
export function CrmMergeSelectionButton(props: {
  selected: EntityData[];
  onMerged: () => void;
}) {
  const canMerge = useCanMerge();
  const soup = useMaybeSoup();
  const returnFocusToRow = useReturnFocusToRow();
  const selection = () => {
    const found = mergeCandidates(props.selected);
    return found && found.records.length > 1 ? found : undefined;
  };
  return (
    <Show when={canMerge() && selection()}>
      {(current) => (
        <Button
          variant="secondary"
          class="p-1 px-2 bg-surface"
          data-owns-enter
          onClick={(event) =>
            openMerge(current(), {
              onMerged: props.onMerged,
              returnFocus: returnFocusToOpener(
                event.currentTarget,
                soup && returnFocusToRow(soup, current())
              ),
            })
          }
        >
          <GitMergeIcon class="size-4" />
          {t('crm.mergeButton')}
        </Button>
      )}
    </Show>
  );
}
