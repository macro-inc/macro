import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { globalSplitManager } from '@app/signal/splitLayout';
import { openFolderIds } from '@components/app/split-layout/open-folders';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { fireAndForget } from '@core/util/fireAndForget';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import type { Span } from '@macro-inc/observability';
import { createFolderList, type FolderRow } from '@queries/storage/folder-list';
import { createProject } from '@queries/storage/projects';
import { Button, CommandMenuSearchInput, CommandMenuShell, Dialog } from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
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
  folderPicker,
  folderTreeKeyStep,
  indexFolders,
  initialFolderView,
  newFolderParentKey,
  type PickerFolder,
  ROOT_KEY,
  reconcileFolderView,
  revealFolder,
  searchFolderRows,
  searchRowKey,
  toggleFolder,
} from './folder-destinations';
import { createMoveEntitiesToFolder } from './move-entities-to-folder';

/**
 * Where the items went (a null id is My Drive, outside every folder) and how
 * many moved: items already there stay put.
 */
export type MovedFolder = { id: string | null; name: string; count: number };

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
 * One picker write as an interaction trace: the click, the folder it creates
 * and the move, findable by name.
 */
async function pickerOperation<T>(
  name: string,
  attributes: Record<string, string | number>,
  operation: (span: Span) => Promise<T>
): Promise<T> {
  const interaction = beginInteraction(name, { attributes });
  try {
    return await interaction.span.run(() => operation(interaction.span));
  } catch (error) {
    interaction.span.error(error);
    throw error;
  } finally {
    interaction.end();
  }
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
  // Undefined until the user expands or chooses a row: until then the view
  // follows the folder list as it loads.
  const [userView, setUserView] = createSignal<FolderPickerView>();
  // The chosen result's key, so a refresh of the results keeps it chosen.
  const [searchKey, setSearchKey] = createSignal<string>();
  const [createIn, setCreateIn] = createSignal<string>();

  const folders = createMemo(() => {
    const loaded = folderList.folders();
    const known = new Set(loaded.map((folder) => folder.id));
    return [...loaded, ...created().filter((folder) => !known.has(folder.id))];
  });
  const picker = createMemo(() =>
    folderPicker({
      folders: folders(),
      userId: userId(),
      entities: props.entities,
      rootName: t('drive.myDrive'),
      sharedName: t('drive.sharedFolders'),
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
    const folder = picker().byKey.get(view().active);
    return folder?.state === 'available'
      ? { kind: 'folder', folder }
      : undefined;
  };

  const activeRowId = () => {
    if (searching())
      return searchRows().length ? searchRowId(id, activeSearch()) : undefined;
    return folderRowId(id, view().active);
  };

  // A tree row scrolls its own line into view, not the branch under it.
  const revealActive = () => {
    const rowId = activeRowId();
    const row = rowId ? document.getElementById(rowId) : null;
    const line = row?.matches('[data-folder-row]')
      ? row
      : row?.querySelector(':scope > [data-folder-row]');
    line?.scrollIntoView({ block: 'nearest' });
  };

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
          props.onMoved({ ...folder, count: moving.length });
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

  const startCreate = () => {
    const parentKey = newFolderParentKey(picker(), view().active);
    setUserView(revealFolder(picker(), view(), parentKey));
    setCreateIn(parentKey);
  };

  const finishCreate = () => {
    setCreateIn(undefined);
    searchInput.focus();
  };

  // A failed write leaves the field open with the name, to retry or cancel.
  const commitCreate = async (name: string) => {
    const parentKey = createIn();
    if (parentKey === undefined || dismissed) return;
    const folder = await pickerOperation(
      'entity.move_picker.create_folder',
      { 'move.source': 'bulk_move' },
      (span) =>
        newFolder(span, name, parentKey === ROOT_KEY ? undefined : parentKey)
    );
    if (!folder || dismissed) return;
    setUserView(revealFolder(picker(), view(), folder.id));
    finishCreate();
    revealActive();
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
      const next = folderTreeKeyStep(picker(), view(), key);
      if (next !== view()) setUserView(next);
    }
    revealActive();
  };

  const hint = () => {
    if (isPending()) return t('entityActions.movePickerMoving');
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
          disabled={isPending()}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            setSearchKey(undefined);
            revealActive();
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
                  setUserView(toggleFolder(picker(), view(), key))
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
          // Keeps a new folder's name field from committing on blur.
          onMouseDown={(event) => event.preventDefault()}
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
