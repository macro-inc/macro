import { openBulkEditModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import { leaveDeletedTasks } from '@app/features/tasks-view/leave-deleted-tasks';
import { t } from '@app/lib/i18n';
import { isRecord, useOptionalSplitRouter } from '@app/lib/split-router';
import type { SplitRouter } from '@app/lib/split-router/router/create-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import { globalRemoveFromSplitHistory } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { type EmailEntity, type EntityData, isEmailEntity } from '@entity';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg?component-solid';
import { raceTimeout, until } from '@solid-primitives/promise';
import { createSignal } from 'solid-js';
import type { SoupRow } from '../create-soup-state';
import { removeTrashedEmailsFromHistory } from '../email-trash-history';
import { restoreSoupFocus, trashEmails, undoTrashWithNotice } from '../utils';
import type { EntityActionListState } from './entity-action-context';

type TrashedEmailThreads = {
  handle: ReturnType<typeof trashEmails>;
  /** The threads are back (Undo, or a failed Trash): the browser's Back and Forward reach them again. */
  releaseHistory: () => void;
};

/**
 * Move email threads to Trash and drop them from split history.
 *
 * Emails never reach the confirmation modal: `createBulkDeleteDssItemsMutation`
 * cannot delete them at all, and the TRASH label is reversible, so the Undo
 * toast is the safety net the modal gives everything else.
 */
function trashEmailThreads(emails: EmailEntity[]): TrashedEmailThreads {
  const handle = trashEmails(
    emails.map((email) => ({ id: email.id, linkId: email.linkId }))
  );
  const releaseHistory = removeTrashedEmailsFromHistory(
    emails.map(({ id }) => id)
  );

  return { handle, releaseHistory };
}

/** How long the list waits for the row after the restore settles. */
const RESTORED_ROW_WAIT_MS = 5_000;

function reportTrashedEmails(
  { handle, releaseHistory }: TrashedEmailThreads,
  count: number,
  /** Takes over confirming the Undo, including any replay the cursor waits for. */
  onUndo?: (undone: Promise<void>, ready: () => Promise<boolean>) => void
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
            const replays: Promise<boolean>[] = [];
            const undone = undoTrashWithNotice(handle, {
              restored: () => {
                restored = true;
                releaseHistory();
                if (!onUndo)
                  toast.success(t('entityActions.toastRestoredFromTrash'));
              },
              failed: () =>
                toast.failure(t('entityActions.toastRestoreFromTrashFailed')),
              onQueuedRestore: (settled) => {
                replays.push(settled);
              },
            });
            onUndo?.(undone, async () => {
              await undone;
              return restored && (await Promise.all(replays)).every(Boolean);
            });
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
    // A failed Trash puts the threads back, as Undo does.
    releaseHistory();
    toast.failure(t('entityActions.toastMoveToTrashFailed'));
  });
}

/**
 * Undo hands the keyboard back to the list at once. After a successful
 * restore it refocuses the row if listed and the user has stayed in place.
 */
async function refocusAfterUndo(
  soup: EntityActionListState,
  restoreRowId: string | undefined,
  leftOnRowId: string | undefined,
  undoReady: () => boolean | undefined,
  isCurrentList: () => boolean
): Promise<boolean> {
  if (!isCurrentList()) return false;
  // Focusing the row the list is on gives a list without a soup view (Mail's)
  // the keyboard; a soup view takes it from restoreSoupFocus.
  const restoreFocus = soup.restoreFocus ?? restoreSoupFocus;
  const current = soup.focus.id();
  const focusRow = soup.restoreRowFocus ?? soup.focus.set;
  if (current !== undefined) focusRow(current);
  await restoreFocus(
    current === undefined ? undefined : soup.items.get(current)?.original.id
  );
  if (!restoreRowId) return false;
  const keyboard = document.activeElement;
  // Moved on means another row had the focus while the row was coming back:
  // a list may drop a vanished row's focus, or keep it and hand it back as
  // the row returns, but neither is the person's doing.
  let movedOn = false;
  const trackNavigation = () => {
    const focused = soup.focus.id();
    if (![undefined, leftOnRowId, restoreRowId].includes(focused))
      movedOn = true;
  };
  await until(() => {
    trackNavigation();
    return !isCurrentList() || undoReady() !== undefined;
  });
  if (!isCurrentList() || !undoReady()) return false;
  const listed = await raceTimeout(
    until(() => {
      trackNavigation();
      return !isCurrentList() || soup.items.get(restoreRowId);
    }),
    RESTORED_ROW_WAIT_MS
  );
  if (!listed || listed === true || !isCurrentList()) return false;
  if (movedOn) return true;
  const focused = soup.focus.id();
  if (![undefined, leftOnRowId, restoreRowId].includes(focused)) return true;
  const now = document.activeElement;
  if (keyboard && !keyboard.isConnected) return true;
  if (now !== keyboard && now !== document.body) return true;
  focusRow(restoreRowId);
  await restoreFocus(listed.original.id);
  return true;
}

/** After Undo, refocuses the restored row, or says the restore happened when
 * the list doesn't show it again in time. */
async function confirmUndoInList(
  soup: EntityActionListState,
  ready: () => Promise<boolean>,
  restoreRowId: string | undefined,
  leftOnRowId: string | undefined,
  isCurrentList: () => boolean
) {
  // The row may appear optimistically, then vanish when a list refresh
  // completes during the restore. Keep the keyboard on the list and wait
  // for the write's answer before the list starts looking for the row.
  const [undoReady, setUndoReady] = createSignal<boolean>();
  const refocused = refocusAfterUndo(
    soup,
    restoreRowId,
    leftOnRowId,
    undoReady,
    isCurrentList
  );
  let canRefocus = false;
  try {
    canRefocus = await ready();
  } finally {
    setUndoReady(canRefocus);
  }
  const listed = await refocused;
  if (canRefocus && !listed)
    toast.success(t('entityActions.toastRestoredFromTrash'));
}

function listFocusGuard(soup: EntityActionListState): () => boolean {
  const focusScope = soup.focusScope;
  if (focusScope) {
    const scope = focusScope();
    return () => scope !== undefined && focusScope() === scope;
  }

  const activeSplit = () => globalSplitManager()?.activeSplit?.();
  const split = activeSplit();
  const { id, type } = split?.content() ?? {};
  return () => {
    const active = activeSplit();
    const content = active?.content();
    return (
      active?.id === split?.id && content?.id === id && content?.type === type
    );
  };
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
function createDeletionCleanup(router: SplitRouter | undefined) {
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
        const removeAfterNavigation = async () => {
          // Let the caller leave the deleted item before pruning cancels navigation.
          await Promise.resolve();
          await splitManager.settled();
          if (globalSplitManager() !== splitManager) return;
          if (router) await leaveDeletedTasks(router, [...ids]);
          if (globalSplitManager() !== splitManager) return;
          globalRemoveFromSplitHistory(splitManager, (entry) => {
            if (ids.has(entry.id)) return true;
            const location = entry.entryMetadata;
            if (!isRecord(location) || !isRecord(location.route)) return false;
            const matches = location.route.matches;
            if (!Array.isArray(matches)) return false;
            const leaf: unknown = matches.at(-1);
            if (
              !isRecord(leaf) ||
              (leaf.id !== 'tasks-task' &&
                leaf.id !== 'tasks-project-task' &&
                leaf.id !== 'tasks-time-task') ||
              !isRecord(leaf.params)
            )
              return false;
            return (
              typeof leaf.params.taskId === 'string' &&
              ids.has(leaf.params.taskId)
            );
          });
        };
        fireAndForget(removeAfterNavigation(), 'entity.delete.history');
      }
      return newlyDeleted;
    },
  };
}

export const makeDeleteAction = (options: MakeDeleteOptions) => {
  const { userId } = options;
  const router = useOptionalSplitRouter();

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

    const cleanup = createDeletionCleanup(router);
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

    const cleanup = createDeletionCleanup(router);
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
      const trashed = trashEmailThreads(emailEntities);

      soup.selection.clear();
      const next = nextSurvivingRow([...trashedIds]);
      if (next || hadPartialDeletion) {
        soup.focus.set(next?.id);
      }
      soup.onEmailTrash?.(trashedIds, next?.original);
      const leftOnRowId = soup.focus.id();
      const isCurrentList = listFocusGuard(soup);

      reportTrashedEmails(trashed, emailEntities.length, (_undone, ready) =>
        fireAndForget(
          confirmUndoInList(
            soup,
            ready,
            restoreRowId,
            leftOnRowId,
            isCurrentList
          ),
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
