import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { openFolderIds } from '@components/app/split-layout/open-folders';
import { toast } from '@core/component/Toast/Toast';
import { enableProjectFolders } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { fireAndForget } from '@core/util/fireAndForget';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import { type Span, Telemetry } from '@macro-inc/observability';
import { createFolderList, type FolderRow } from '@queries/storage/folder-list';
import { createProject } from '@queries/storage/projects';
import { Button, CommandMenuSearchInput, CommandMenuShell, Dialog } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import type { EntityData } from '../types/entity';
import { EntityActionSelection } from './components/EntityActionSelection';
import {
  FolderPickerResults,
  FolderPickerTree,
  folderRowId,
  searchRowId,
} from './components/FolderPicker';
import {
  activeSearchIndex,
  canTakeItems,
  entitiesToMove,
  type FolderPickerView,
  type FolderSearchRow,
  type FolderTreeKey,
  firstSearchKey,
  folderPicker,
  folderTreeKeyStep,
  indexFolders,
  initialFolderView,
  newFolderParentKey,
  type PickerFolder,
  ROOT_KEY,
  reconcileFolderView,
  revealFolder,
  rowShown,
  searchFolderRows,
  searchRowKey,
  toggleFolder,
  visibleFolders,
} from './folder-destinations';
import { createMoveEntitiesToFolder } from './move-entities-to-folder';

/**
 * Where the items went (a null id is My Drive, outside every folder) and how
 * many moved: items already there stay put. `afterClose` is set when the
 * picker was cancelled or closed while the move ran: the caller reports the
 * move but leaves selection and focus alone, since the user has moved on.
 */
export type MovedFolder = {
  id: string | null;
  name: string;
  count: number;
  afterClose: boolean;
};

type MoveTarget =
  | { kind: 'folder'; folder: PickerFolder }
  | { kind: 'create'; name: string };

const TREE_KEYS: Record<string, FolderTreeKey> = {
  ArrowDown: 'ArrowDown',
  ArrowUp: 'ArrowUp',
  ArrowRight: 'ArrowRight',
  ArrowLeft: 'ArrowLeft',
  Home: 'Home',
  End: 'End',
};

/**
 * One picker write as one trace, with the folder it creates and the move as
 * children. A write span, not an interaction: an interaction's window would
 * stay open across the network waits and take in unrelated views.
 */
function pickerOperation<T>(
  name: string,
  attributes: Record<string, string | number>,
  operation: (span: Span) => Promise<T>
): Promise<T> {
  return Telemetry.span(name, async (span) => {
    for (const [key, value] of Object.entries(attributes))
      span.setAttr(key, value);
    try {
      return await operation(span);
    } catch (error) {
      span.error(error);
      throw error;
    }
  });
}

/** The arrow a key press means: arrows, plus Ctrl+J and Ctrl+K. */
function arrowKey(event: KeyboardEvent): FolderTreeKey | undefined {
  if (event.ctrlKey && event.key === 'j') return 'ArrowDown';
  if (event.ctrlKey && event.key === 'k') return 'ArrowUp';
  return TREE_KEYS[event.key];
}

export const BulkMoveToProjectView = (props: {
  entities: EntityData[];
  onMoved: (folder: MovedFolder) => void;
  onCancel: () => void;
  onError?: (error: unknown) => void;
}) => {
  const id = createUniqueId();
  const userId = useUserId();
  const projectFoldersFlag = useFeatureFlag(enableProjectFolders);
  const projectFoldersEnabled = () =>
    !projectFoldersFlag().loading && projectFoldersFlag().enabled;
  const folderList = createFolderList();
  const moveEntities = createMoveEntitiesToFolder('bulk_move');
  const [attachHotkeys] = useHotkeyDOMScope('bulk-move-to-project', true);
  let searchInput!: HTMLInputElement;
  onMount(() => attachHotkeys(searchInput));
  // Set on Cancel or close: a create or move still in flight stops there.
  let dismissed = false;
  onCleanup(() => {
    dismissed = true;
  });
  const [query, setQuery] = createSignal('');
  const [isPending, setIsPending] = createSignal(false);
  // Folders made here show at once, before the folder list refetches.
  const [created, setCreated] = createSignal<readonly FolderRow[]>([]);
  // Made here and since listed: the list decides from then on, so a folder
  // deleted elsewhere goes away.
  const listed = new Set<string>();
  // Undefined until the user expands or chooses a row: until then the view
  // follows the folder list as it loads.
  const [userView, setUserView] = createSignal<FolderPickerView>();
  // The chosen result's key, so a refresh of the results keeps it chosen, or
  // chooses nothing once it is gone.
  const [searchKey, setSearchKey] = createSignal<string>();
  const [createIn, setCreateIn] = createSignal<string>();
  // While a new folder's write runs, search waits: its results would
  // replace the tree, and the name field whose write it is.
  const [isCreating, setIsCreating] = createSignal(false);

  const folders = createMemo(() => {
    const loaded = folderList.folders();
    const known = new Set(loaded.map((folder) => folder.id));
    for (const folder of created())
      if (known.has(folder.id)) listed.add(folder.id);
    return [
      ...loaded,
      ...created().filter(
        (folder) => !known.has(folder.id) && !listed.has(folder.id)
      ),
    ];
  });
  const picker = createMemo(() =>
    folderPicker({
      folders: folders(),
      userId: userId(),
      entities: props.entities,
      rootName: t('drive.myDrive'),
      sharedName: t('drive.sharedFolders'),
      hideProjectFolders: !projectFoldersEnabled(),
    })
  );
  const view = createMemo(() => {
    const chosen = userView();
    if (chosen) return reconcileFolderView(picker(), chosen);
    return initialFolderView(picker(), {
      entities: props.entities,
      openFolderIds: openFolderIds(globalSplitManager()),
    });
  });

  const searching = () => query().trim().length > 0;
  const searchRows = createMemo(() =>
    searchFolderRows(picker(), query(), openFolderIds(globalSplitManager()))
  );
  const activeSearch = createMemo(() =>
    activeSearchIndex(searchRows(), searchKey())
  );

  const target = (): MoveTarget | undefined => {
    if (searching()) {
      const row = searchRows()[activeSearch()];
      return canTakeItems(row) ? row : undefined;
    }
    const key = view().active;
    const folder = key === undefined ? undefined : picker().byKey.get(key);
    return folder?.state === 'available'
      ? { kind: 'folder', folder }
      : undefined;
  };

  const activeRowId = createMemo(() => {
    if (searching())
      return activeSearch() < 0 ? undefined : searchRowId(id, activeSearch());
    const key = view().active;
    return key === undefined ? undefined : folderRowId(id, key);
  });

  // A tree row scrolls its own line into view, not the branch under it.
  const revealActive = () => {
    const rowId = activeRowId();
    const row = rowId ? document.getElementById(rowId) : null;
    const line = row?.matches('[data-folder-row]')
      ? row
      : row?.querySelector(':scope > [data-folder-row]');
    line?.scrollIntoView({ block: 'nearest' });
  };
  // Where the chosen tree row sits among the shown rows: a refresh can move
  // it (a rename or a move elsewhere) without changing its id. Results' ids
  // are their places.
  const activePlace = createMemo(() => {
    const key = view().active;
    if (searching() || key === undefined) return -1;
    return visibleFolders(picker(), view().expanded).findIndex(
      (row) => row.key === key
    );
  });
  // Keeps the chosen row in sight as it changes, by key or by search, and
  // when the folder list moves it. A refresh that leaves it in place, or a
  // branch opened or closed above it, doesn't scroll back to it.
  createEffect(
    on([activeRowId, activePlace, picker], ([rowId, place, tree], before) => {
      if (before) {
        const [rowBefore, placeBefore, treeBefore] = before;
        const listMovedIt = place !== placeBefore && tree !== treeBefore;
        if (rowId === rowBefore && !listMovedIt) return;
      }
      revealActive();
    })
  );

  const chooseResult = (row: FolderSearchRow | undefined) => {
    if (row) setSearchKey(searchRowKey(row));
  };

  const newFolder = (parent: Span, name: string, parentId?: string) =>
    parent.span('entity.create_folder', async (span) => {
      span.setAttr('folder.parent', parentId ?? 'root');
      const folderId = await createProject({
        name,
        parentId,
        source: 'bulk_move',
      });
      span.setAttr('create.outcome', folderId ? 'created' : 'failed');
      if (!folderId) {
        span.error('Folder create failed');
        toast.failure(t('create.failedToCreateFolder'));
        return undefined;
      }
      span.setAttr('folder.id', folderId);
      setCreated((list) => [
        ...list,
        {
          id: folderId,
          name,
          parentId: parentId ?? null,
          userId: userId() ?? '',
        },
      ]);
      return { id: folderId, name };
    });

  const moveTo = async (target: MoveTarget) => {
    setIsPending(true);
    let moved = false;
    try {
      moved = await pickerOperation(
        'entity.move_picker.move',
        { 'move.source': 'bulk_move', 'move.target': target.kind },
        async (span) => {
          const folder =
            target.kind === 'folder'
              ? { id: target.folder.id, name: target.folder.name }
              : await newFolder(span, target.name);
          if (!folder || dismissed) return false;
          const moving = entitiesToMove(
            props.entities,
            folder.id,
            indexFolders(folders())
          );
          await span.run(() => moveEntities(moving, folder));
          props.onMoved({
            ...folder,
            count: moving.length,
            afterClose: dismissed,
          });
          return true;
        }
      );
    } catch (error) {
      console.error('Failed to move entities to folder:', error);
      props.onError?.(error);
    } finally {
      setIsPending(false);
      // The field was disabled while moving; give the keyboard back to retry.
      if (!moved && !dismissed) searchInput.focus();
    }
  };

  const move = (next: MoveTarget | undefined) => {
    if (next && !isPending() && createIn() === undefined)
      fireAndForget(moveTo(next), 'bulk-move-to-project');
  };

  const moveToKey = (key: string) => {
    const folder = picker().byKey.get(key);
    if (folder?.state === 'available') move({ kind: 'folder', folder });
  };

  // The new folder's field stays on screen until it closes: closing a branch
  // above it would drop the name, or a write still running. The folder it is
  // in stays open while it shows.
  const changeTree = (next: FolderPickerView) => {
    const naming = createIn();
    if (next === view()) return;
    if (naming !== undefined && !rowShown(picker(), next.expanded, naming))
      return;
    setUserView(next);
  };

  const startCreate = () => {
    const parentKey = newFolderParentKey(picker(), view().active);
    setUserView(revealFolder(picker(), view(), parentKey));
    setCreateIn(parentKey);
  };

  const finishCreate = () => {
    setCreateIn(undefined);
    searchInput.focus();
  };

  const createInTree = async (name: string, parentKey: string) => {
    setIsCreating(true);
    try {
      return await pickerOperation(
        'entity.move_picker.create_folder',
        { 'move.source': 'bulk_move' },
        (span) =>
          newFolder(span, name, parentKey === ROOT_KEY ? undefined : parentKey)
      );
    } finally {
      setIsCreating(false);
    }
  };

  // A failed write leaves the field open with the name, to retry or cancel.
  const commitCreate = async (name: string) => {
    const parentKey = createIn();
    if (parentKey === undefined || dismissed || isCreating()) return;
    const folder = await createInTree(name, parentKey);
    if (!folder || dismissed) return;
    setUserView(revealFolder(picker(), view(), folder.id));
    finishCreate();
  };

  const onSearchKeyDown = (event: KeyboardEvent) => {
    // Keys that pick an IME candidate belong to the IME.
    if (event.isComposing) return;
    if (event.key === 'Enter') {
      event.preventDefault();
      move(target());
      return;
    }
    const key = arrowKey(event);
    if (!key) return;
    if (searching()) {
      if (key !== 'ArrowDown' && key !== 'ArrowUp') return;
      event.preventDefault();
      const last = searchRows().length - 1;
      const step = key === 'ArrowDown' ? 1 : -1;
      chooseResult(
        searchRows()[Math.min(Math.max(activeSearch() + step, 0), last)]
      );
    } else {
      event.preventDefault();
      changeTree(folderTreeKeyStep(picker(), view(), key));
    }
  };

  const hint = () => {
    if (isPending()) return t('entityActions.movePickerMoving');
    if (createIn() !== undefined)
      return t('entityActions.movePickerNamingHint');
    if (searching()) return t('entityActions.movePickerSearchHint');
    return t('entityActions.movePickerKeyboardHint');
  };

  return (
    <CommandMenuShell>
      <CommandMenuShell.Header>
        <CommandMenuSearchInput
          ref={searchInput}
          aria-label={t('entityActions.movePickerSearch')}
          role="combobox"
          aria-expanded="true"
          aria-haspopup={searching() ? 'listbox' : 'tree'}
          aria-autocomplete="list"
          aria-controls={searching() ? `${id}-results` : `${id}-tree`}
          aria-activedescendant={activeRowId()}
          placeholder={t('entityActions.movePickerSearch')}
          value={query()}
          disabled={isPending() || isCreating()}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            // Results replace the tree, and the new folder's field with it.
            if (searching()) setCreateIn(undefined);
            // What Enter moves to is what the field showed when typed: a
            // result that loads later doesn't take over.
            setSearchKey(firstSearchKey(searchRows()));
          }}
          onKeyDown={onSearchKeyDown}
        />
      </CommandMenuShell.Header>
      <CommandMenuShell.Toolbar class="flex-col items-start gap-2 px-4 py-3">
        <Dialog.Title class="text-sm font-medium text-ink">
          {t('entityActions.movePickerTitle', {
            count: props.entities.length,
          })}
        </Dialog.Title>
        <EntityActionSelection entities={props.entities} />
      </CommandMenuShell.Toolbar>
      <CommandMenuShell.Body class="flex flex-col">
        <div class="flex min-h-0 flex-col">
          <Show
            when={searching()}
            fallback={
              <FolderPickerTree
                id={id}
                picker={picker()}
                view={view()}
                loading={folderList.isPending()}
                createIn={createIn()}
                onChoose={(key) => setUserView({ ...view(), active: key })}
                onToggle={(key) =>
                  changeTree(toggleFolder(picker(), view(), key))
                }
                onMove={moveToKey}
                onCommitCreate={commitCreate}
                onCancelCreate={finishCreate}
              />
            }
          >
            <FolderPickerResults
              id={id}
              rows={searchRows()}
              active={activeSearch()}
              onChoose={chooseResult}
              onMove={(row) => {
                chooseResult(row);
                move(canTakeItems(row) ? row : undefined);
              }}
            />
          </Show>
        </div>
      </CommandMenuShell.Body>
      <Dialog.Footer class="gap-2 px-4 py-2">
        <Show when={!searching()}>
          <Button
            variant="ghost"
            size="sm"
            class="shrink-0"
            disabled={isPending() || createIn() !== undefined}
            onClick={startCreate}
          >
            <FolderPlusIcon class="size-4" />
            {t('entityActions.movePickerNewFolder')}
          </Button>
        </Show>
        <span
          role="status"
          class="min-w-0 flex-1 truncate text-xs text-ink-extra-muted mobile:sr-only"
        >
          {hint()}
        </span>
        <Button
          variant="ghost"
          size="sm"
          class="ml-auto shrink-0"
          onClick={() => {
            dismissed = true;
            props.onCancel();
          }}
        >
          {t('common.cancel')}
        </Button>
        <Button
          variant="primary"
          size="sm"
          class="shrink-0"
          loading={isPending()}
          disabled={!target() || createIn() !== undefined}
          onClick={() => move(target())}
        >
          {t('entityActions.movePickerMove')}
        </Button>
      </Dialog.Footer>
    </CommandMenuShell>
  );
};
