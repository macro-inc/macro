import type { ListView } from '@app/constants/list-views';
import {
  resolveMarkEntitiesDoneVariables,
  restoreSoupFocus,
} from '@app/features/next-soup/utils';
import { t } from '@app/lib/i18n';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { toast } from '@core/component/Toast/Toast';
import type { HotkeyGroup } from '@core/hotkey/types';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import type { NotificationSource } from '@notifications';
import {
  type NotificationEntityRef,
  toNotificationEntityRef,
} from '@queries/notification/entity-mutations';
import { type UndoHandle, useMutationUndoContext } from '@queries/undo';
import { useMutation } from '@tanstack/solid-query';
import type {
  EntityActionListState,
  EntityActionNavigationHandler,
} from './entity-action-context';
import {
  createGraphqlDoneOperation,
  type DoneEntityKey,
  doneEntityKey,
} from './graphql-done-operation';
import type { MarkDoneDelegate, PreparedMarkDone } from './mark-done-delegate';
import { createMarkedDoneNotice } from './marked-done-notice';
import { movesOnWithout, stayOnOpenEntity } from './open-entity';
import { focusRestoredRow } from './restore-row-focus';

// Valid list views where the mark done should be allowed to run
const VALID_MARK_DONE_LIST_VIEWS: `${ListView}-${string}`[] = [
  'home-signal',
  'home-noise',
  'mail-important',
  'mail-all',
  // These are original email rows; Done remains email archive, not reminder completion.
  'mail-reminders',
  'mail-noise',
  'mail-favorites',
  // Calendar lists invite threads from the "all" email view, so done rows
  // stay in place and flip to the done state exactly like mail "All".
  'mail-calendar',
  // Focus rows are signal threads; done archives them like Signal does.
  'mail-focus',
  'mail-shared',
  'mail-archived',
  // Search lists done and open rows alike, like mail "All": a marked row flips
  // to done (or drops out of a not-done filter) and focus moves on.
  'search-all',
];

export const canExecuteMarkDoneOnView = (view: ListView, tabId: string) => {
  return VALID_MARK_DONE_LIST_VIEWS.includes(`${view}-${tabId}`);
};

/** Already-done emails coexist with actionable rows in unified
 * collections, so mark-done skips them rather than acknowledging twice. */
const isDoneEmail = (e: EntityData) => e.type === 'email' && e.done === true;

type MakeMarkDoneOptions = {
  userId?: () => string | undefined;
  notificationSource: () => NotificationSource;
  /** When provided, undo entries pushed by this action are dropped from
   *  the undo stack when the group is disposed. */
  hotkeyGroup?: HotkeyGroup;
  /** A list that completes its own rows; its rows skip the entity path. */
  delegate?: () => MarkDoneDelegate | undefined;
};

type GraphqlDoneOperation = ReturnType<typeof createGraphqlDoneOperation>;

type MarkDoneVariables = {
  operation?: GraphqlDoneOperation;
  entities: EntityData[];
  emailIds: string[];
  notificationIdsByEntity: ReadonlyMap<DoneEntityKey, string[]>;
  scopeChannelThreads: boolean;
  /** ID-scoped targets for channel rows the entity endpoint cannot express. */
  notificationIds: string[];
  /** Entity-wide targets used only by the initial committed mark-done. */
  notificationEntities: NotificationEntityRef[];
  /** `undone` settles once the Undo's write has, for rows it brings back. */
  restoreFocus?: (undone?: Promise<unknown>) => void;
  /** Suppress the "Marked as done" toast, e.g. for send-triggered mark done
   *  where it would replace the send toast. */
  silent?: boolean;
  /** Receives the undo handle once the mark-done is pushed onto the undo
   *  stack, so callers (e.g. undo-send) can reverse it programmatically. */
  onUndoHandle?: (handle: UndoHandle) => void;
  /** Navigates the view back to the marked entity on undo, when marking done
   *  navigated away to the next item. */
  navigateBack?: () => void;
  /** Undo leaves focus where it is: the done left the list on the entity it
   *  shows open. */
  keepFocusOnUndo?: boolean;
};

type MarkDoneExecuteOpts = Pick<
  MarkDoneVariables,
  'silent' | 'onUndoHandle' | 'navigateBack' | 'keepFocusOnUndo'
>;

type MarkDoneExecuteWithSoupOpts = MarkDoneExecuteOpts & {
  anchorKey?: string;
  nextEntityId?: string;
};

type ToastVariables = Pick<
  MarkDoneVariables,
  | 'entities'
  | 'restoreFocus'
  | 'silent'
  | 'onUndoHandle'
  | 'navigateBack'
  | 'keepFocusOnUndo'
>;

/** Undo puts the cursor back on the row it was on before the done. */
function restoreFocusTo(soup: EntityActionListState, rowId: string) {
  // A grouped row that comes back under another group has a new id.
  const entityId = soup.items.get(rowId)?.original.id;
  const listed = () =>
    soup.items.get(rowId)?.id ??
    (entityId === undefined ? undefined : soup.items.get(entityId)?.id);
  return (undone?: Promise<unknown>) =>
    fireAndForget(
      focusRestoredRow({
        listed,
        cursor: soup.focus.id,
        focus: soup.focus.set,
        undone,
      }),
      'next-soup'
    );
}

/** Undo hands the keyboard back to the list, unless the done kept it open. */
function refocusListAfterUndo(variables: ToastVariables) {
  if (variables.keepFocusOnUndo) return;
  fireAndForget(restoreSoupFocus(variables.entities[0]?.id), 'next-soup');
}

/** Puts the cursor, the keyboard and the preview back where the done left. */
function returnAfterUndo(variables: ToastVariables, undone?: Promise<unknown>) {
  variables.restoreFocus?.(undone);
  refocusListAfterUndo(variables);
  variables.navigateBack?.();
}

type DelegatedMarkDoneVariables = ToastVariables & {
  prepared: PreparedMarkDone;
  /** Reverses the latest commit; replaced by each redo. */
  undo: { current?: () => Promise<void> };
};

type DelegatedMarkDoneContext = {
  /** Shows rows a delegated done hid; replaced by each redo. */
  show: () => void;
  /** Settles once the latest commit lands, which an earlier Undo waits for;
   *  replaced by each redo. */
  commit: PendingDoneUndo;
  committed: boolean;
  handle?: UndoHandle;
};

/** Reverses a delegated done once its commit lands. Rows hidden before the
 *  commit show only then, or the list's removal of them would hide them again. */
async function reverseDelegatedDone(
  variables: DelegatedMarkDoneVariables,
  context: DelegatedMarkDoneContext,
  committed: boolean
) {
  if (!(await context.commit.result)) return;
  await variables.undo.current?.();
  if (!committed) context.show();
}

/** The notice's Undo: reverses that done, saying so when it can't. */
function undoFromNotice(handle: UndoHandle) {
  fireAndForget(
    handle.undo({
      onError: () => toast.failure(t('entityActions.toastUndoFailed')),
    }),
    'next-soup'
  );
}

/** Says what was saved: rows that stayed open, or only their notifications. */
function markDoneToastMessage(
  total: number,
  operation: GraphqlDoneOperation
): string {
  const completed = operation.completedCount();
  if (operation.hasFailures()) {
    if (completed === total)
      return t('entityActions.toastMarkedDoneNotificationsUnsaved', {
        count: total,
      });
    return t('entityActions.toastMarkedDonePartialUnsaved', {
      completed: String(completed),
      count: total,
    });
  }
  if (operation.hasNoopRows())
    return t('entityActions.toastMarkedDonePartial', {
      completed: String(completed),
      count: total,
    });
  if (total > 1)
    return t('entityActions.toastMarkedDoneCount', { count: total });
  return t('entityActions.toastMarkedDone');
}

type PendingDoneUndo = {
  requested: boolean;
  result: Promise<boolean>;
  finish: (accepted: boolean) => void;
};

function createPendingDoneUndo(): PendingDoneUndo {
  let finish!: PendingDoneUndo['finish'];
  const result = new Promise<boolean>((resolve) => {
    finish = resolve;
  });
  return { requested: false, result, finish };
}

type MarkDoneContext = {
  operation: GraphqlDoneOperation;
  pendingUndo: PendingDoneUndo;
  /** Settles once the latest redo's write does, which an Undo waits for. */
  redone?: Promise<unknown>;
  registration?: {
    handle: UndoHandle;
    dismiss: () => void;
    showToast: () => void;
  };
};

/** Must be invoked inside a component tree that provides MutationUndoProvider. */
export const makeMarkDoneAction = (options: MakeMarkDoneOptions) => {
  const splitPanel = useSplitPanel();

  // Channel and channel_thread entities share the same notification bucket.
  // The inbox renders them as separate rows, so marking a channel as done
  // should not clear thread notifications.
  //
  // TODO: This should probably be the default case everywhere, or we should
  // rework how notifications are sent to not be under just the 'channel'
  // entity
  const scopeChannelNotificationsToEntity = () =>
    splitPanel?.handle.content().id === 'home' ||
    splitPanel?.handle.referredFrom() === 'home';

  const { notificationSource, hotkeyGroup } = options;
  const { pushUndo } = useMutationUndoContext();
  // A delegating list's rows with nothing to acknowledge are skipped too.
  const isMarkDoneTarget = (entity: EntityData) =>
    !isDoneEmail(entity) && options.delegate?.()?.canComplete(entity) !== false;

  const registerUndo = (
    variables: MarkDoneVariables,
    context: MarkDoneContext
  ) => {
    let disposed = false;
    const notice = createMarkedDoneNotice(() => undoFromNotice(handle));
    const dismiss = notice.dismiss;
    const restoreFocus = () => {
      dismiss();
      returnAfterUndo(variables);
    };
    const showToast = () => {
      if (variables.silent || disposed) return;
      const total = variables.entities.length;
      const failed = context.operation.hasFailures();
      const partial = failed || context.operation.hasNoopRows();
      const message = markDoneToastMessage(total, context.operation);
      if (partial) notice.alert(message);
      else notice.show(message);
    };
    const stackHandle = pushUndo({
      label: 'Mark Done',
      undo: async () => {
        context.pendingUndo.requested = true;
        context.operation.applyUndone();
        // Display and focus reverse now; the write must wait for exact IDs.
        restoreFocus();
        if (!(await context.pendingUndo.result)) return;
        await context.redone;
        await context.operation.undo();
      },
      redo: async () => {
        context.operation.reapply();
        const redone = context.operation.redo();
        context.redone = Promise.allSettled([redone]);
        try {
          await redone;
        } catch (err) {
          dismiss();
          throw err;
        }
      },
      redoAppliesAtOnce: true,
      onRedone: showToast,
    });
    const handle: UndoHandle = {
      ...stackHandle,
      dispose: () => {
        disposed = true;
        stackHandle.dispose();
        dismiss();
      },
    };
    context.registration = { handle, dismiss, showToast };
    hotkeyGroup?.addDisposer(handle.dispose);
    showToast();
    variables.onUndoHandle?.(handle);
  };

  const mutation = useMutation<void, Error, MarkDoneVariables, MarkDoneContext>(
    () => ({
      onMutate: (variables) => {
        const operation = createGraphqlDoneOperation(variables);
        variables.operation = operation;
        const context: MarkDoneContext = {
          operation,
          pendingUndo: createPendingDoneUndo(),
        };
        registerUndo(variables, context);
        return context;
      },
      mutationFn: async (variables) => {
        await variables.operation?.execute();
      },
      onSuccess: (_data, _variables, context) => {
        if (!context) return;
        const { operation, pendingUndo, registration } = context;
        // A late Done acknowledgement must not settle the newer Undo display
        // intent before its reversal has written anything.
        if (!pendingUndo.requested) operation.settle();

        const accepted = operation.hasAccepted();
        if (!accepted) {
          registration?.handle.dispose();
          registration?.dismiss();
        } else if (operation.hasFailures() || operation.hasNoopRows()) {
          registration?.dismiss();
          if (!pendingUndo.requested) registration?.showToast();
          else if (operation.hasFailures()) {
            toast.alert(t('entityActions.toastMarkDoneUnsaved'));
          }
        }
        pendingUndo.finish(accepted);
      },
      onError: (_err, _variables, context) => {
        context?.registration?.handle.dispose();
        context?.registration?.dismiss();
        context?.operation.rollback();
        context?.pendingUndo.finish(false);
        toast.failure(t('entityActions.toastMarkDoneFailed'));
      },
    })
  );

  // Announced as the rows hide, like the entity path. An Undo before the
  // commit lands brings the rows back only once its reversal has landed too:
  // shown earlier, the list's removal of the committed rows would hide them
  // again until then.
  const registerDelegatedUndo = (
    variables: DelegatedMarkDoneVariables,
    context: DelegatedMarkDoneContext
  ) => {
    const count = variables.entities.length;
    let disposed = false;
    const notice = createMarkedDoneNotice(() => undoFromNotice(handle));
    const dismiss = notice.dismiss;
    const showToast = () => {
      if (variables.silent || disposed) return;
      notice.show(
        count > 1
          ? t('entityActions.toastMarkedDoneCount', { count })
          : t('entityActions.toastMarkedDone')
      );
    };
    const stackHandle = pushUndo({
      label: 'Mark Done',
      undo: async () => {
        dismiss();
        const committed = context.committed;
        if (committed) context.show();
        const undone = reverseDelegatedDone(variables, context, committed);
        // Before the write lands, so a key pressed meanwhile keeps its row.
        returnAfterUndo(variables, undone);
        await undone;
      },
      redo: async () => {
        const show = variables.prepared.hide();
        const commit = createPendingDoneUndo();
        context.show = show;
        context.commit = commit;
        context.committed = false;
        try {
          const { undo } = await variables.prepared.commit();
          variables.undo.current = undo;
        } catch (err) {
          dismiss();
          show();
          commit.finish(false);
          throw err;
        }
        context.committed = true;
        commit.finish(true);
      },
      redoAppliesAtOnce: true,
      onRedone: showToast,
    });
    const handle: UndoHandle = {
      ...stackHandle,
      dispose: () => {
        disposed = true;
        stackHandle.dispose();
        dismiss();
      },
    };
    context.handle = handle;
    hotkeyGroup?.addDisposer(handle.dispose);
    showToast();
    variables.onUndoHandle?.(handle);
  };

  // Rows of a delegating list complete as that list's items: hidden at
  // once, committed and undone through the delegate.
  const delegatedMutation = useMutation<
    void,
    Error,
    DelegatedMarkDoneVariables,
    DelegatedMarkDoneContext
  >(() => ({
    onMutate: (variables) => {
      const context: DelegatedMarkDoneContext = {
        show: variables.prepared.hide(),
        commit: createPendingDoneUndo(),
        committed: false,
      };
      registerDelegatedUndo(variables, context);
      return context;
    },
    mutationFn: async (variables) => {
      const { undo } = await variables.prepared.commit();
      variables.undo.current = undo;
    },
    onSuccess: (_data, _variables, context) => {
      if (!context) return;
      context.committed = true;
      context.commit.finish(true);
    },
    onError: (_err, _variables, context) => {
      context?.handle?.dispose();
      context?.show();
      context?.commit.finish(false);
      toast.failure(t('entityActions.toastMarkDoneFailed'));
    },
  }));

  const canExecute = (entity: EntityData): boolean => {
    const delegated = options.delegate?.()?.canComplete(entity);
    if (delegated !== undefined) return delegated;
    if (entity.type === 'channel_message') {
      return false;
    }
    if (entity.type === 'channel_thread') {
      return scopeChannelNotificationsToEntity();
    }
    if (
      entity.type === 'email' ||
      entity.type === 'channel' ||
      entity.type === 'chat' ||
      // Agent-session rows exist in the inbox only through their settled /
      // waiting-for-input / mentioned notifications, so done resolves to
      // those notification ids like every other notification-backed type.
      entity.type === 'agent_session' ||
      entity.type === 'document' ||
      entity.type === 'project' ||
      entity.type === 'foreign' ||
      // A calendar event row exists in Signal only through its not-done
      // reminder notification, so done resolves to those notification ids.
      entity.type === 'calendar_event'
    ) {
      return true;
    }

    return false;
  };

  const execute = async (
    entities: EntityData[],
    restoreFocus?: (undone?: Promise<unknown>) => void,
    opts?: MarkDoneExecuteOpts
  ): Promise<void> => {
    // Skip already-done emails so a mixed selection (e.g. done + not-done rows
    // in mail "All") doesn't re-archive the done ones or overcount the toast.
    const targets = [
      ...new Map(
        entities
          .filter(isMarkDoneTarget)
          .map((entity) => [doneEntityKey(entity), entity])
      ).values(),
    ];
    if (targets.length === 0) return;

    const prepared = options.delegate?.()?.prepare(targets);
    if (prepared) {
      await delegatedMutation.mutateAsync({
        entities: targets,
        prepared,
        undo: {},
        restoreFocus,
        silent: opts?.silent,
        onUndoHandle: opts?.onUndoHandle,
        navigateBack: opts?.navigateBack,
        keepFocusOnUndo: opts?.keepFocusOnUndo,
      });
      return;
    }

    const source = notificationSource();
    const scopeChannelNotifications = scopeChannelNotificationsToEntity();

    // A whole-channel row in the new inbox intentionally excludes notification
    // stacks rendered as separate thread rows. The entity endpoint cannot
    // express "channel except its threads", so only that selective case keeps
    // an initial ID-scoped write. Channel-thread rows can use their canonical
    // message entity because reply notifications point back to it as their
    // secondary entity.
    const selectiveChannelEntities: EntityData[] = scopeChannelNotifications
      ? targets.filter((entity) => entity.type === 'channel')
      : [];
    const selectiveChannelIds =
      selectiveChannelEntities.length === 0
        ? []
        : resolveMarkEntitiesDoneVariables({
            entities: selectiveChannelEntities,
            notificationSource: source,
            scopeChannelNotificationsToEntity: true,
          }).notificationIds;

    const notificationEntities = targets.flatMap((entity) => {
      if (selectiveChannelEntities.includes(entity)) return [];
      const entityRef = toNotificationEntityRef(entity);
      return entityRef ? [entityRef] : [];
    });

    const notificationIdsByEntity = new Map<DoneEntityKey, string[]>();
    for (const entity of targets) {
      notificationIdsByEntity.set(
        doneEntityKey(entity),
        resolveMarkEntitiesDoneVariables({
          entities: [entity],
          notificationSource: source,
          scopeChannelNotificationsToEntity: scopeChannelNotifications,
        }).notificationIds
      );
    }

    await mutation.mutateAsync({
      entities: targets,
      emailIds: targets
        .filter((entity) => entity.type === 'email')
        .map((entity) => entity.id),
      notificationIdsByEntity,
      scopeChannelThreads: scopeChannelNotifications,
      notificationIds: selectiveChannelIds,
      notificationEntities,
      restoreFocus,
      silent: opts?.silent,
      onUndoHandle: opts?.onUndoHandle,
      navigateBack: opts?.navigateBack,
      keepFocusOnUndo: opts?.keepFocusOnUndo,
    });
  };

  const executeWithSoup = async (
    entities: EntityData[],
    soup: EntityActionListState,
    onNavigate?: EntityActionNavigationHandler,
    opts?: MarkDoneExecuteWithSoupOpts
  ) => {
    // Apply execute's already-done filter up front so navigation, selection
    // clearing, collapse, and the undo target all reflect what's actually
    // marked (and nothing happens when nothing will be).
    const targets = entities.filter(isMarkDoneTarget);
    if (targets.length === 0) return;

    const focusedIdBeforeMarkDone = opts?.anchorKey ?? soup.focus.id();
    const markedEntityIds = new Set(targets.map((entity) => entity.id));
    const movesOnBeforeFold = movesOnWithout(soup, markedEntityIds);
    const adjacentRow = (direction: 1 | -1) => {
      let previousCandidateIndex: number | undefined;

      for (let distance = 1; distance <= soup.items.count(); distance++) {
        const candidate = soup.navigate.peekOffset(direction * distance, {
          wrapNavigation: false,
          skipGroupHeaders: true,
          skipLoadMore: true,
        });

        // Peeking clamps at list boundaries, so a repeated index means there
        // are no more candidates in this direction.
        if (!candidate || candidate.index === previousCandidateIndex) return;
        previousCandidateIndex = candidate.index;

        if (
          candidate.row.id === focusedIdBeforeMarkDone ||
          markedEntityIds.has(candidate.row.original.id)
        ) {
          continue;
        }

        return candidate.row;
      }
    };
    const fallbackNextRow = adjacentRow(1) ?? adjacentRow(-1);
    const nextRow = opts?.nextEntityId
      ? (soup.items.get(opts.nextEntityId) ?? fallbackNextRow)
      : fallbackNextRow;

    let folded = false;
    if (soup.collapseEntity.shouldCollapse()) {
      const collapse = soup.collapseEntity.callback();
      if (collapse) {
        await Promise.all(targets.map((entity) => collapse(entity.id)));
        folded = true;
      }
    }

    // A row opened while the rows fold is the one the list shows. With
    // nothing open by then (a closed preview, a keyboard move's preview still
    // due), the list goes on as it was when the done began.
    const movesOn = soup.openEntity?.()
      ? movesOnWithout(soup, markedEntityIds)
      : movesOnBeforeFold;

    // Only a delegating list keeps rows on purpose; elsewhere a row still
    // listed now is about to leave with the next read.
    const unfoldKept = () => {
      if (!folded) return;
      unfoldKeptRows(
        soup,
        targets.filter(
          (entity) => options.delegate?.()?.canComplete(entity) !== undefined
        )
      );
    };

    if (!movesOn) {
      // Other rows than the open one went: the open row, its preview and
      // undo all stay where they are.
      stayOnOpenEntity(soup, markedEntityIds);
      try {
        await execute(targets, undefined, { ...opts, keepFocusOnUndo: true });
      } finally {
        unfoldKept();
      }
      return;
    }

    const restoreFocus = focusedIdBeforeMarkDone
      ? restoreFocusTo(soup, focusedIdBeforeMarkDone)
      : undefined;

    soup.selection.clear();

    if (nextRow) {
      soup.focus.set(nextRow.id);
    } else {
      soup.focus.set(undefined);
    }

    if (onNavigate) {
      onNavigate({
        actionId: 'mark-done',
        entity: nextRow?.original,
      });
    }

    // When marking done navigated the view to the next item, undo navigates
    // back to the marked entity through the same callback.
    const firstEntity = targets[0];
    const navigateBack =
      opts?.navigateBack ??
      (onNavigate && firstEntity
        ? () =>
            onNavigate({
              actionId: 'mark-done',
              entity: firstEntity,
            })
        : undefined);

    try {
      await execute(targets, restoreFocus, { ...opts, navigateBack });
    } finally {
      unfoldKept();
    }
  };

  return { canExecute, execute, executeWithSoup };
};

/**
 * Unfolds the rows a done folded away that the list still shows once the done
 * settles: own work the feed keeps in place, or rows a failed done restored.
 * Lists key swipe rows their own way, so `expandEntity` takes entity ids.
 */
function unfoldKeptRows(
  soup: EntityActionListState,
  entities: readonly EntityData[]
) {
  const expand = soup.expandEntity?.callback();
  if (!expand) return;
  const listed = new Set<string>();
  for (let index = 0; index < soup.items.count(); index++) {
    const row = soup.items.at(index);
    if (row) listed.add(row.original.id);
  }
  for (const entity of entities) {
    if (listed.has(entity.id)) expand(entity.id);
  }
}
