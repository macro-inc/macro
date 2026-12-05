import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { openFolderIds } from '@components/app/split-layout/open-folders';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { fireAndForget } from '@core/util/fireAndForget';
import FolderPlusIcon from '@icon/system/regular/folder-plus.svg';
import { createFolderList, type FolderRow } from '@queries/storage/folder-list';
import { createProject } from '@queries/storage/projects';
import { Button, CommandMenuSearchInput, CommandMenuShell, Dialog } from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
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
  revealFolder,
  searchFolderRows,
  toggleFolder,
} from './folder-destinations';
import { createMoveEntitiesToFolder } from './move-entities-to-folder';

/** Where the items went; a null id is My Drive, outside every folder. */
export type MovedFolder = { id: string | null; name: string };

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

/** The arrow a key press means: arrows, plus Ctrl+J and Ctrl+K. */
function arrowKey(event: KeyboardEvent): FolderTreeKey | undefined {
  if (event.ctrlKey && event.key === 'j') return 'ArrowDown';
  if (event.ctrlKey && event.key === 'k') return 'ArrowUp';
  return TREE_KEYS[event.key];
}

const isMovable = (row: FolderSearchRow | undefined) =>
  row?.kind === 'create' || row?.folder.state === 'available';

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
  let body!: HTMLDivElement;
  onMount(() => attachHotkeys(searchInput));
  const [query, setQuery] = createSignal('');
  const [isPending, setIsPending] = createSignal(false);
  // Folders made here show at once, before the folder list refetches.
  const [created, setCreated] = createSignal<readonly FolderRow[]>([]);
  // Undefined until the user expands or chooses a row: until then the view
  // follows the folder list as it loads.
  const [userView, setUserView] = createSignal<FolderPickerView>();
  const [searchIndex, setSearchIndex] = createSignal<number>();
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
  const view = () =>
    userView() ??
    initialFolderView(picker(), {
      entities: props.entities,
      openFolderIds: openFolderIds(globalSplitManager()),
    });

  const searching = () => query().trim().length > 0;
  const searchRows = createMemo(() =>
    searchFolderRows(picker(), query(), openFolderIds(globalSplitManager()))
  );
  const activeSearch = () =>
    searchIndex() ?? Math.max(searchRows().findIndex(isMovable), 0);

  const target = (): MoveTarget | undefined => {
    if (searching()) {
      const row = searchRows()[activeSearch()];
      return isMovable(row) ? row : undefined;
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

  const revealActive = () =>
    body
      .querySelector('[aria-selected="true"] > [data-folder-row]')
      ?.scrollIntoView({ block: 'nearest' });

  const newFolder = async (name: string, parentId?: string) => {
    const folderId = await createProject({
      name,
      parentId,
      source: 'bulk_move',
    });
    if (!folderId) {
      toast.failure(t('create.failedToCreateFolder'));
      return undefined;
    }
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
  };

  const moveTo = async (target: MoveTarget) => {
    setIsPending(true);
    try {
      const folder =
        target.kind === 'folder'
          ? { id: target.folder.id, name: target.folder.name }
          : await newFolder(target.name);
      if (!folder) return;
      await moveEntities(
        entitiesToMove(props.entities, folder.id, indexFolders(folders())),
        folder
      );
      props.onMoved(folder);
    } catch (error) {
      console.error('Failed to move entities to folder:', error);
      props.onError?.(error);
    } finally {
      setIsPending(false);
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
    if (parentKey === undefined) return;
    const folder = await newFolder(
      name,
      parentKey === ROOT_KEY ? undefined : parentKey
    );
    if (!folder) return;
    setUserView(revealFolder(picker(), view(), folder.id));
    finishCreate();
    revealActive();
  };

  const onSearchKeyDown = (event: KeyboardEvent) => {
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
      setSearchIndex(Math.min(Math.max(activeSearch() + step, 0), last));
    } else {
      event.preventDefault();
      setUserView(folderTreeKeyStep(picker(), view(), key));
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
          aria-controls={searching() ? `${id}-results` : `${id}-tree`}
          aria-activedescendant={activeRowId()}
          placeholder={t('entityActions.movePickerSearch')}
          value={query()}
          disabled={isPending()}
          onInput={(event) => {
            setQuery(event.currentTarget.value);
            setSearchIndex(undefined);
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
        <div ref={body} class="flex min-h-0 flex-col">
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
              onChoose={setSearchIndex}
              onMove={(index) => {
                setSearchIndex(index);
                move(target());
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
          onClick={props.onCancel}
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
