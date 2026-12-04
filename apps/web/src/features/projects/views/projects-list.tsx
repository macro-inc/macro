import { useListInteractions } from '@app/components/list';
import { createListFindController } from '@app/components/list/find/create-list-find-controller';
import { ListFindBar } from '@app/components/list/find/ListFindBar';
import { useListFindHotkeys } from '@app/components/list/find/use-list-find-hotkeys';
import { ListViewport } from '@app/components/list/ListViewport';
import { TaskGroupHeader } from '@app/features/tasks-view/components/task-list/TaskGroupHeader';
import { runHotkeyCommand } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { EntitySelectionToolbarModal } from '@entity/EntitySelectionToolbarModal';
import type { Property } from '@property/types';
import { Button } from '@ui';
import {
  type Accessor,
  createSignal,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import type { ProjectsContext } from '../context/projects-context';
import type {
  createProjectCollection,
  ProjectListItem,
} from '../primitives/project-collection';
import {
  PROJECT_GRID_COLUMNS,
  PROJECT_TOUCH_GRID_COLUMNS,
  ProjectListHeader,
  ProjectRow,
} from '../project-row';
import {
  createProjectRowMenus,
  type ProjectRowMenuHost,
} from './project-row-menus';

export type ProjectsListProps = ProjectRowMenuHost & {
  collection: ReturnType<typeof createProjectCollection>;
  commands: ReturnType<ProjectsContext['createCommands']>;
  definitions: Accessor<readonly Property[]>;
  scopeId: string;
  isActive: Accessor<boolean>;
  /**
   * The list's name for Cmd+F, which finds within its loaded projects where
   * the host's search box would take the key; without it the list has none.
   */
  findListName?: string;
  /** The focusable grid, for callers that hand keyboard focus back. */
  ref?: (element: HTMLDivElement) => void;
  loadingContent: JSX.Element;
  errorContent: JSX.Element;
  emptyContent: JSX.Element;
};

/** A project row's Cmd+F key: its row id; headers and load-more rows have none. */
const projectRowFindKey = (row: ProjectListItem) =>
  row.kind === 'entity' ? row.id : undefined;

/**
 * The project rows with their group headers, menus, keyboard model,
 * selection and paging. The host owns the header and the list's states.
 */
export function ProjectsList(props: ProjectsListProps) {
  const collection = props.collection;
  const list = collection.list;
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [timestampHeaderWidth, setTimestampHeaderWidth] =
    createSignal<number>();
  let grid: HTMLDivElement | undefined;
  const columns = () =>
    isTouchDevice() ? PROJECT_TOUCH_GRID_COLUMNS : PROJECT_GRID_COLUMNS;
  const menus = createProjectRowMenus({
    host: props,
    list,
    commands: props.commands,
    definition: (id) =>
      props
        .definitions()
        .find((property) => property.propertyDefinitionId === id),
    focusList: () => grid?.focus(),
  });
  const interaction = useListInteractions({
    controller: list,
    scopeId: props.scopeId,
    enabled: props.isActive,
    scrollHandle: virtualizer,
    element: () => grid,
    activation: {
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
      alternateDescription: 'Open project in new split',
    },
    disclosure: {
      isHeader: (row) => row.kind === 'group-header',
      getKey: (row) =>
        row.kind === 'section-header' ? undefined : row.groupId,
      isExpanded: collection.disclosure.isExpanded,
      setExpanded: collection.disclosure.setExpanded,
      getFocusKey: (groupId) =>
        collection
          .items()
          .find((row) => row.kind === 'group-header' && row.groupId === groupId)
          ?.id,
    },
    navigation: {
      onNavigate: (event) => {
        if (
          event.kind === 'move' &&
          event.direction === 1 &&
          collection.hasMore() &&
          !collection.loadingMore() &&
          (!event.result || list.items.count() - event.result.index <= 4)
        )
          fireAndForget(collection.loadMore(), 'projects');
      },
    },
  });
  const checkNearEnd = () => {
    const handle = virtualizer();
    if (handle) collection.setScrollOffset(handle.scrollOffset);
    if (
      handle &&
      handle.scrollSize - handle.scrollOffset - handle.viewportSize < 300 &&
      collection.hasMore() &&
      !collection.loadingMore()
    )
      fireAndForget(collection.loadMore(), 'projects');
  };
  const find = createListFindController({
    viewKind: 'projects',
    rows: collection.items,
    keyOf: projectRowFindKey,
    textOf: (row) => (row.kind === 'entity' ? row.entity.project.name : ''),
    root: viewport,
    scrollToIndex: (index) =>
      virtualizer()?.scrollToIndex(index, { align: 'center' }),
    firstVisibleIndex: () => {
      const handle = virtualizer();
      return handle?.findItemIndex(handle.scrollOffset);
    },
    paging: {
      hasMore: collection.hasMore,
      loadMore: collection.loadMore,
    },
    searchInList: (text) => {
      collection.setSearch(text);
      runHotkeyCommand(props.scopeId, TOKENS.soup.searchList);
    },
    fallbackFocus: () => grid?.focus({ preventScroll: true }),
  });
  useListFindHotkeys({
    scopeId: props.scopeId,
    find,
    enabled: () => props.isActive() && props.findListName !== undefined,
  });
  const backgroundError = () => {
    const state = collection.state();
    return state.kind === 'ready' ? state.backgroundError : undefined;
  };
  return (
    <>
      <div
        ref={(element) => {
          grid = element;
          props.ref?.(element);
        }}
        role="grid"
        aria-label="Projects"
        aria-multiselectable="true"
        aria-activedescendant={list.focus.key()}
        tabIndex={0}
        class="soup-list @container/u-list relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden px-2 @min-[640px]/u-list:px-3 mobile:px-1 outline-none"
        style={{
          '--task-updated-header-width':
            timestampHeaderWidth() === undefined
              ? undefined
              : `${timestampHeaderWidth()}px`,
        }}
      >
        <Show when={find.isOpen() && props.findListName}>
          {(listName) => (
            <ListFindBar controller={find} listName={listName()} />
          )}
        </Show>
        <ProjectListHeader
          onSortUpdated={() => collection.setSort('updated')}
          updatedSelected={collection.sort() === 'updated'}
          onTimestampWidthChange={setTimestampHeaderWidth}
        />
        <Show when={backgroundError()}>
          <p role="status" class="px-3 text-xs text-ink-muted">
            Could not refresh projects. Showing the last loaded list.
          </p>
        </Show>
        <Switch>
          <Match when={collection.state().kind === 'loading'}>
            {props.loadingContent}
          </Match>
          <Match when={collection.state().kind === 'error'}>
            {props.errorContent}
          </Match>
          <Match when={collection.items().length === 0}>
            {props.emptyContent}
          </Match>
          <Match when={true}>
            <ListViewport
              touchInset
              findKey={projectRowFindKey}
              viewportRef={setViewport}
              ref={(handle) => {
                setVirtualizer(handle);
                handle?.scrollTo(collection.scrollOffset());
              }}
              items={collection.items()}
              isSticky={(row) => row.kind === 'group-header'}
              focusedIndex={list.focus.index()}
              onScroll={checkNearEnd}
            >
              {(row) => (
                <Switch>
                  <Match when={row.kind === 'group-header' ? row : undefined}>
                    {(group) => (
                      <TaskGroupHeader
                        row={group()}
                        columnCount={columns().length}
                        groupBy={collection.groupBy()}
                        expanded={collection.disclosure.isExpanded(
                          group().groupId
                        )}
                        focused={list.focus.isFocused(group().id)}
                        onFocus={() =>
                          list.focus.set(group().id, { reason: 'hover' })
                        }
                        onToggle={() =>
                          list.activate.key(group().id, { reason: 'pointer' })
                        }
                      />
                    )}
                  </Match>
                  <Match when={row.kind === 'entity' ? row : undefined}>
                    {(item) => (
                      <menus.Menu entity={item().entity} rowId={item().id}>
                        <ProjectRow
                          rowId={item().id}
                          row={item().entity}
                          definitions={props.definitions()}
                          highlighted={list.focus.isFocused(item().id)}
                          checked={list.selection.isSelected(item().id)}
                          onFocus={() =>
                            list.focus.set(item().id, { reason: 'hover' })
                          }
                          onChecked={(selected, range) =>
                            interaction.selection.set(item().id, selected, {
                              range,
                            })
                          }
                          onOpen={(event) => {
                            if (event.ctrlKey || event.metaKey)
                              interaction.selection.toggle(item().id);
                            else
                              list.activate.key(item().id, {
                                reason: 'pointer',
                                metadata: { event, newSplit: event.shiftKey },
                              });
                          }}
                          onSave={(property, value) =>
                            props.commands.saveProperty(
                              item().entity.id,
                              property,
                              value
                            )
                          }
                        />
                      </menus.Menu>
                    )}
                  </Match>
                  <Match when={row.kind === 'load-more' ? row : undefined}>
                    {(more) => (
                      <div role="row" id={more().id}>
                        <div
                          role="gridcell"
                          aria-colspan={columns().length}
                          class="flex justify-center py-2"
                        >
                          <Button
                            variant="secondary"
                            data-owns-enter
                            disabled={collection.loadingMore()}
                            onClick={() =>
                              list.activate.key(more().id, {
                                reason: 'pointer',
                              })
                            }
                          >
                            {collection.loadingMore()
                              ? 'Loading…'
                              : 'Load more projects'}
                          </Button>
                        </div>
                      </div>
                    )}
                  </Match>
                </Switch>
              )}
            </ListViewport>
          </Match>
        </Switch>
        <Show when={list.selection.count()}>
          <EntitySelectionToolbarModal
            selectedCount={list.selection.count()}
            onClose={interaction.selection.clear}
            list={() => grid}
          />
        </Show>
      </div>
      <menus.Dialogs />
    </>
  );
}
