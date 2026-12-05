import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { globalRemoveFromSplitHistory } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { type EmailEntity, type EntityData, isEmailEntity } from '@entity';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg?component-solid';
import { raceTimeout, until } from '@solid-primitives/promise';
import type { SoupRow } from '../create-soup-state';
import { restoreSoupFocus, trashEmails, undoTrashWithNotice } from '../utils';
import type { EntityActionListState } from './entity-action-context';

/**
 * Move email threads to Trash and drop them from split history.
 *
 * Emails never reach the confirmation modal: `createBulkDeleteDssItemsMutation`
 * cannot delete them at all, and the TRASH label is reversible, so the Undo
 * toast is the safety net the modal gives everything else.
 */
function trashEmailThreads(emails: EmailEntity[]) {
  const handle = trashEmails(
    emails.map((email) => ({ id: email.id, linkId: email.linkId }))
  );

  const splitManager = globalSplitManager();
  if (splitManager) {
    const entityIdSet = new Set(emails.map(({ id }) => id));
    globalRemoveFromSplitHistory(splitManager, (entry) =>
      entityIdSet.has(entry.id)
    );
  }

  return handle;
}

/** How long Undo waits for its restored row to be listed before it leaves
 * the list's focus where the Trash put it. */
const RESTORED_ROW_WAIT_MS = 5_000;

function reportTrashedEmails(
  handle: ReturnType<typeof trashEmails>,
  count: number,
  /** Takes over confirming the Undo; `restored` says whether it went through. */
  onUndo?: (undone: Promise<void>, restored: () => boolean) => void
) {
  const toastId = toast.success(
    count > 1
      ? t('entityActions.toastMovedCountToTrash', { count })
      : t('entityActions.toastMovedToTrash'),
    {
      dismissStyle: 'icon',
      actionLayout: 'inline',
      actions: [
        {
          label: t('entityActions.undo'),
          icon: ArrowCounterClockwise,
          onClick: () => {
            if (toastId != null) toast.dismiss(toastId);
            // A host that shows the rows again confirms the Undo itself;
            // without one, the restore happens off screen.
            let restored = false;
            const undone = undoTrashWithNotice(handle, {
              restored: () => {
                restored = true;
                if (!onUndo)
                  toast.success(t('entityActions.toastRestoredFromTrash'));
              },
              failed: () =>
                toast.failure(t('entityActions.toastRestoreFromTrashFailed')),
            });
            onUndo?.(undone, () => restored);
            fireAndForget(undone, 'email.trash.undo');
          },
          keepFocus: true,
        },
      ],
      duration: 10_000,
    }
  );

  // Surface background API failures
  handle.done.catch(() => {
    toast.failure(t('entityActions.toastMoveToTrashFailed'));
  });
}

/**
 * Undo hands the keyboard back to the list (pressing it from the keyboard took
 * focus out), and
 * the list's focus back to the row it was on before the Trash, once that row
 * is listed again, unless the list or the keyboard was moved on meanwhile.
 */
async function refocusAfterUndo(
  soup: EntityActionListState,
  restoreRowId: string | undefined,
  leftOnRowId: string | undefined
): Promise<boolean> {
  // Focusing the row the list is on gives a list without a soup view (Mail's)
  // the keyboard; a soup view takes it from restoreSoupFocus.
  const current = soup.focus.id();
  if (current !== undefined) soup.focus.set(current);
  await restoreSoupFocus(
    current === undefined ? undefined : soup.items.get(current)?.original.id
  );
  if (!restoreRowId) return false;
  const keyboard = document.activeElement;
  // Moved on means another row had the focus while the row was coming back:
  // a list may drop a vanished row's focus, or keep it and hand it back as
  // the row returns, but neither is the person's doing.
  let movedOn = false;
  const listed = await raceTimeout(
    until(() => {
      const focused = soup.focus.id();
      if (![undefined, leftOnRowId, restoreRowId].includes(focused))
        movedOn = true;
      return soup.items.get(restoreRowId);
    }),
    RESTORED_ROW_WAIT_MS
  );
  if (!listed) return false;
  if (movedOn) return true;
  const focused = soup.focus.id();
  if (![undefined, leftOnRowId, restoreRowId].includes(focused)) return true;
  const now = document.activeElement;
  if (now !== keyboard && now !== document.body) return true;
  soup.focus.set(restoreRowId);
  await restoreSoupFocus(listed.original.id);
  return true;
}

/** After Undo, refocuses the restored row, or says the restore happened when
 * the list doesn't show it again in time. */
async function confirmUndoInList(
  soup: EntityActionListState,
  undone: Promise<void>,
  restored: () => boolean,
  restoreRowId: string | undefined,
  leftOnRowId: string | undefined
) {
  const listed = await refocusAfterUndo(soup, restoreRowId, leftOnRowId);
  await undone;
  if (!listed && restored())
    toast.success(t('entityActions.toastRestoredFromTrash'));
}

type MakeDeleteOptions = {
  userId: () => string | undefined;
  /** True when the viewer administers the given team. */
  isTeamAdmin?: (teamId: string) => boolean;
  /** True when the viewer administers a team that `memberUserId` belongs to. */
  isAdminOfTeammate?: (memberUserId: string) => boolean;
  onDeleted?: (entities: EntityData[]) => void;
  /** The Undo of emails `execute` moved to Trash, before they are restored. */
  onTrashUndone?: (emails: EmailEntity[], undone: Promise<void>) => void;
};

/** Cleanup follows confirmed outcomes, not whether the dialog eventually closes. */
function createDeletionCleanup() {
  const deletedIds = new Set<string>();
  return {
    deletedIds,
    confirm: (entities: EntityData[]) => {
      const newlyDeleted = entities.filter((entity) => {
        if (deletedIds.has(entity.id)) return false;
        deletedIds.add(entity.id);
        return true;
      });
      if (newlyDeleted.length === 0) return newlyDeleted;
      const splitManager = globalSplitManager();
      if (splitManager) {
        const ids = new Set(newlyDeleted.map((entity) => entity.id));
        globalRemoveFromSplitHistory(splitManager, (entry) =>
          ids.has(entry.id)
        );
      }
      return newlyDeleted;
    },
  };
}

export const makeDeleteAction = (options: MakeDeleteOptions) => {
  const { userId } = options;

  const canExecute = (entity: EntityData): boolean => {
    if (entity.type === 'database') return entity.grant === 'owner';
    if (entity.type === 'email') {
      return true;
    }
    if (entity.type === 'channel') {
      if (entity.ownerId === userId()) return true;
      if (entity.channelType === 'team') {
        return (
          !!entity.teamId && (options.isTeamAdmin?.(entity.teamId) ?? false)
        );
      }
      if (entity.channelType === 'private' || entity.channelType === 'public') {
        return (
          entity.isParticipant !== false &&
          !!entity.ownerId &&
          (options.isAdminOfTeammate?.(entity.ownerId) ?? false)
        );
      }
      return false;
    }
    if (entity.type === 'project' && entity.initiativeId) {
      return false;
    }
    // The types the delete mutation supports; it skips any other.
    if (
      entity.type !== 'agent_session' &&
      entity.type !== 'document' &&
      entity.type !== 'chat' &&
      entity.type !== 'project' &&
      entity.type !== 'call' &&
      entity.type !== 'routine'
    ) {
      return false;
    }
    return entity.ownerId === userId();
  };

  const execute = async (entities: EntityData[]) => {
    const emails = entities.filter(isEmailEntity);
    const rest = entities.filter((e) => e.type !== 'email');

    if (emails.length > 0) {
      const onUndo = options.onTrashUndone;
      reportTrashedEmails(
        trashEmailThreads(emails),
        emails.length,
        onUndo && ((undone) => onUndo(emails, undone))
      );
      options.onDeleted?.(emails);
    }

    if (rest.length === 0) return;

    const cleanup = createDeletionCleanup();
    openBulkEditModal({
      view: 'delete',
      entities: rest,
      onPartialDelete: (deleted) => {
        const confirmed = cleanup.confirm(deleted);
        if (confirmed.length > 0) options.onDeleted?.(confirmed);
      },
      onFinish: () => {
        const confirmed = cleanup.confirm(rest);
        if (confirmed.length > 0) options.onDeleted?.(confirmed);
      },
    });
  };

  const executeWithSoup = async (
    entities: EntityData[],
    soup: EntityActionListState
  ) => {
    const focusedBefore = soup.focus.id();
    const currentIndex = soup.focus.index();
    const nextRow =
      soup.items.at(currentIndex + 1) ?? soup.items.at(currentIndex - 1);
    const isFocusableRow = (row: SoupRow | undefined): row is SoupRow =>
      row !== undefined &&
      !row.getIsGrouped() &&
      !row.getIsLoadMore() &&
      (!row.group || row.group.isExpanded());
    const captureAnchor = (row: SoupRow | undefined) =>
      isFocusableRow(row)
        ? { rowId: row.id, entityId: row.original.id }
        : undefined;
    const requestedIds = new Set(entities.map((entity) => entity.id));
    const anchorNavigation = {
      wrapNavigation: false,
      skipGroupHeaders: true,
      skipLoadMore: true,
      skip: (row: SoupRow) => requestedIds.has(row.original.id),
    };
    // Capture identities while the focused row still exists. The immediate
    // neighbour can belong to the selected block, so also remember the first
    // non-target row on either side. Do not retain mutable row-store proxies.
    const focusAnchors = [
      captureAnchor(nextRow),
      captureAnchor(soup.navigate.peekOffset(1, anchorNavigation)?.row),
      captureAnchor(soup.navigate.peekOffset(-1, anchorNavigation)?.row),
    ];

    const emailEntities = entities.filter(isEmailEntity);
    const nonEmailEntities = entities.filter((e) => e.type !== 'email');

    const cleanup = createDeletionCleanup();
    let remainingEntities: EntityData[] = nonEmailEntities;
    let hadPartialDeletion = false;
    const nextSurvivingRow = (alsoRemoved: string[] = []) => {
      // A Trash names every row it takes out, and the row after the cursor
      // can be one of them when the cursor is not on the selection's last row.
      if (!hadPartialDeletion && alsoRemoved.length === 0) return nextRow;
      const removed = new Set([...cleanup.deletedIds, ...alsoRemoved]);
      const survives = (row: SoupRow | undefined): row is SoupRow =>
        isFocusableRow(row) && !removed.has(row.original.id);
      for (const anchor of focusAnchors) {
        if (!anchor || removed.has(anchor.entityId)) continue;
        const keyed = soup.items.get(anchor.rowId);
        const live =
          keyed?.original.id === anchor.entityId
            ? keyed
            : soup.items.get(anchor.entityId);
        if (survives(live) && live.original.id === anchor.entityId) return live;
      }
      // A concurrent refresh can remove both neighbours. Search around the
      // captured position, not the now-missing focus (peekOffset would start
      // from the first/last row). The index is bounded by the current list.
      const count = soup.items.count();
      if (count === 0) return undefined;
      const start = Math.min(Math.max(currentIndex, 0), count - 1);
      for (let index = start; index < count; index += 1) {
        const row = soup.items.at(index);
        if (survives(row)) return row;
      }
      for (let index = start - 1; index >= 0; index -= 1) {
        const row = soup.items.at(index);
        if (survives(row)) return row;
      }
      return undefined;
    };
    const advancePastDeleted = () => {
      soup.selection.clear();
      const next = nextSurvivingRow();
      if (next || hadPartialDeletion) soup.focus.set(next?.id);
      fireAndForget(
        (soup.restoreFocus ?? restoreSoupFocus)(next?.id),
        'entity-actions'
      );
    };

    const trashEmailEntities = () => {
      const trashedIds = new Set(emailEntities.map((entity) => entity.id));
      // Undo focuses again the row the list was on, or the first one trashed.
      const restoreRowId =
        (focusedBefore && soup.items.get(focusedBefore)?.id) ??
        soup.items.get(emailEntities[0].id)?.id;
      const handle = trashEmailThreads(emailEntities);

      soup.selection.clear();
      const next = nextSurvivingRow([...trashedIds]);
      if (next || hadPartialDeletion) {
        soup.focus.set(next?.id);
      }
      const leftOnRowId = soup.focus.id();

      reportTrashedEmails(handle, emailEntities.length, (undone, restored) =>
        fireAndForget(
          confirmUndoInList(soup, undone, restored, restoreRowId, leftOnRowId),
          'entity-actions'
        )
      );

      fireAndForget(
        (soup.restoreFocus ?? restoreSoupFocus)(next?.id),
        'entity-actions'
      );
    };

    if (nonEmailEntities.length > 0) {
      // Handle non-email entities first via the bulk edit modal,
      // then trash emails in onFinish so nextRow/focus are still valid.
      openBulkEditModal({
        view: 'delete',
        entities: nonEmailEntities,
        onPartialDelete: (deleted, remaining) => {
          hadPartialDeletion = true;
          remainingEntities = remaining;
          soup.selection.clear();
          cleanup.confirm(deleted);
        },
        onFinish: () => {
          cleanup.confirm(nonEmailEntities);

          if (emailEntities.length > 0) {
            trashEmailEntities();
          } else {
            advancePastDeleted();
          }
        },
        onCancel: () => {
          const firstRemaining = hadPartialDeletion
            ? remainingEntities.find(
                (entity) =>
                  !cleanup.deletedIds.has(entity.id) &&
                  soup.items.get(entity.id)
              )
            : nonEmailEntities[0];
          const target =
            firstRemaining?.id ??
            (hadPartialDeletion ? nextSurvivingRow()?.id : undefined);
          if (target || hadPartialDeletion) soup.focus.set(target);
          fireAndForget(
            (soup.restoreFocus ?? restoreSoupFocus)(target),
            'entity-actions'
          );
        },
      });
    } else if (emailEntities.length > 0) {
      // Email-only selection: trash immediately
      trashEmailEntities();
    }
  };

  return { canExecute, execute, executeWithSoup };
};
