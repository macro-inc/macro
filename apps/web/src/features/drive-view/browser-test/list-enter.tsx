import '@fontsource-variable/inter';
import '@app/index.css';
import {
  createListController,
  useListInteractions,
} from '@app/components/list';
import {
  ListFilterDropdown,
  ListSortDropdown,
} from '@app/components/view-shell/ListDropdowns';
import { ListHeaderSearch } from '@app/components/view-shell/ListHeader';
import { ViewCreateButton } from '@app/components/view-shell/ViewCreateButton';
import { MultiSelectCheckbox } from '@app/features/entity/components/MultiSelectCheckbox';
import { TutorialRowView } from '@app/features/video-tutorials/components/TutorialEntries';
import {
  SplitPanelContext,
  type SplitPanelContextType,
} from '@components/app/split-layout/context';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { Button, Dropdown } from '@ui';
import { createSignal, For, type ParentProps } from 'solid-js';
import { render } from 'solid-js/web';
import { DriveNavigation } from '../components/drive-navigation';
import { FolderTree } from '../components/folder-tree';
import {
  DRIVE_SORT_OPTIONS,
  type DriveFolderNode,
  type DriveLocation,
  type DriveSort,
} from '../core/types';
import { driveListKeyboard } from '../drive-list-activation';

const FILES = ['Budget 2026', 'Hiring plan', 'Roadmap'];

const FOLDERS: DriveFolderNode[] = [
  { id: 'plans', name: 'Plans', children: [] },
  { id: 'guides', name: 'Guides', children: [] },
];

const FILTER_GROUPS = [
  {
    id: 'type' as const,
    label: 'Type',
    options: [
      { id: 'documents' as const, label: 'Documents' },
      { id: 'pdfs' as const, label: 'PDFs' },
    ],
  },
];

function PlainLocationMenu(props: ParentProps<{ location: DriveLocation }>) {
  return <>{props.children}</>;
}

/**
 * Drive's pane over the real hotkey engine and list controller: its tabs and
 * folder tree, the list header's Filter, Sort, New and Search, and the file
 * grid with Drive's keyboard rules. As in Drive, the grid also holds a retry
 * notice and the tutorial row above the file rows. The outputs record what
 * the keys did.
 */
function Fixture() {
  useHotKeyRoot();
  const [attachPane, scopeId] = useHotkeyDOMScope('drive-pane');
  const [grid, setGrid] = createSignal<HTMLDivElement>();
  const [location, setLocation] = createSignal<DriveLocation>({
    kind: 'tab',
    tab: 'owned',
  });
  const [opened, setOpened] = createSignal('');
  const [checked, setChecked] = createSignal<string[]>([]);
  const [tutorial, setTutorial] = createSignal('');
  const [retries, setRetries] = createSignal(0);
  const [types, setTypes] = createSignal<string[]>([]);
  const [sort, setSort] = createSignal<DriveSort>('updated_at');
  const [search, setSearch] = createSignal('');

  const list = createListController<{ id: string }, { newSplit: boolean }>({
    items: () => FILES.map((id) => ({ id })),
    getKey: (item) => item.id,
    onActivate: (activation) =>
      setOpened(
        activation.metadata?.newSplit
          ? `${activation.key} in a new split`
          : activation.key
      ),
  });
  list.focus.set(FILES[0]);
  const keyboard = driveListKeyboard(
    grid,
    () => list.focus.key() !== undefined
  );
  useListInteractions({
    controller: list,
    scopeId,
    scrollHandle: () => undefined,
    navigation: { onNavigate: keyboard.followHighlight },
    activation: {
      shouldHandleKeyEvent: keyboard.shouldHandleKeyEvent,
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
    },
  });

  const panel = {
    isPanelActive: () => true,
    splitHotkeyScope: scopeId,
  } as SplitPanelContextType;

  const folderId = () => {
    const current = location();
    return current.kind === 'folder' ? current.id : null;
  };
  const where = () => {
    const current = location();
    return current.kind === 'tab'
      ? `tab:${current.tab}`
      : `folder:${current.id}`;
  };

  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      class="min-h-screen bg-page p-8 text-ink"
    >
      <SplitPanelContext.Provider value={panel}>
        <div ref={attachPane} class="flex gap-4 rounded-xl bg-panel p-4">
          <aside class="w-64">
            <DriveNavigation
              location={location()}
              onNavigate={(tab) => setLocation({ kind: 'tab', tab })}
              locationMenu={PlainLocationMenu}
            />
            <FolderTree
              nodes={FOLDERS}
              selectedId={folderId()}
              expandedIds={[]}
              searching={false}
              onToggle={() => {}}
              onSelect={(id) => setLocation({ kind: 'folder', id })}
              locationMenu={PlainLocationMenu}
            />
          </aside>
          <main class="flex min-w-0 flex-1 flex-col gap-3">
            <div class="flex items-center justify-end gap-2">
              <ListFilterDropdown
                label="Filter files"
                groups={FILTER_GROUPS}
                isSelected={(_, id) => types().includes(id)}
                onSelectionChange={(_, id, selected) =>
                  setTypes((current) =>
                    selected
                      ? [...current, id]
                      : current.filter((type) => type !== id)
                  )
                }
              />
              <ListSortDropdown
                label="Sort files"
                value={sort()}
                onChange={setSort}
                options={DRIVE_SORT_OPTIONS}
              />
              <Dropdown placement="bottom-end">
                <Dropdown.Trigger
                  as={ViewCreateButton}
                  presentation="toolbar"
                  menu
                  aria-label="New file or folder in Drive"
                />
                <Dropdown.Content>
                  <Dropdown.Item>Document</Dropdown.Item>
                  <Dropdown.Item>Folder</Dropdown.Item>
                </Dropdown.Content>
              </Dropdown>
              <ListHeaderSearch
                label="Search Drive"
                placeholder="Search files"
                value={search()}
                onValueChange={setSearch}
                focusResults={() => grid()?.focus()}
                registerFocus={() => {}}
              />
            </div>
            <div
              ref={setGrid}
              role="grid"
              aria-label="Drive files"
              aria-activedescendant={list.focus.key()}
              tabIndex={0}
              class="flex flex-col gap-2 outline-none"
            >
              <div role="alert" class="flex items-center gap-2 text-xs">
                More files couldn’t be loaded.
                <Button
                  variant="secondary"
                  onClick={() => setRetries((count) => count + 1)}
                >
                  Try again
                </Button>
              </div>
              <TutorialRowView
                title="Learn how to use Macro Drive"
                snippet="Find every file"
                length="1:15"
                onOpen={() => setTutorial('playing')}
                onDismiss={() => setTutorial('dismissed')}
              />
              <For each={FILES}>
                {(name) => (
                  <div
                    id={name}
                    role="row"
                    class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm"
                    classList={{ 'bg-hover': list.focus.key() === name }}
                  >
                    <div role="gridcell" class="size-5">
                      <MultiSelectCheckbox
                        checked={checked().includes(name)}
                        onChecked={(on) =>
                          setChecked((current) =>
                            on
                              ? [...current, name]
                              : current.filter((file) => file !== name)
                          )
                        }
                      />
                    </div>
                    <div role="gridcell">{name}</div>
                  </div>
                )}
              </For>
            </div>
            <dl class="text-xs text-ink-muted">
              <dt>Opened</dt>
              <dd data-testid="opened">{opened()}</dd>
              <dt>Location</dt>
              <dd data-testid="location">{where()}</dd>
              <dt>Checked</dt>
              <dd data-testid="checked">{checked().join(',')}</dd>
              <dt>Tutorial</dt>
              <dd data-testid="tutorial">{tutorial()}</dd>
              <dt>Retries</dt>
              <dd data-testid="retries">{retries()}</dd>
            </dl>
          </main>
        </div>
      </SplitPanelContext.Provider>
    </div>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
