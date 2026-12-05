import { useListInteractions } from '@app/components/list';
import { createListFindController } from '@app/components/list/find/create-list-find-controller';
import { ListFindBar } from '@app/components/list/find/ListFindBar';
import { useListFindHotkeys } from '@app/components/list/find/use-list-find-hotkeys';
import {
  resolveEntityActionViewContext,
  toEntityActionListState,
  useEntityActionHotkeys,
} from '@app/features/next-soup/actions';
import {
  MaybeSoupEntityActionDrawerManager,
  SoupEntityContextMenu,
} from '@app/features/soup';
import { TutorialRow } from '@app/features/video-tutorials';
import { DEBUG_SETTING_KEYS, useDebugSetting } from '@app/lib/debugSettings';
import { t } from '@app/lib/i18n';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { toast } from '@core/component/Toast/Toast';
import { runHotkeyCommand } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createScrollTopFade } from '@core/util/createScrollTopFade';
import { fireAndForget } from '@core/util/fireAndForget';
import { useIsKeyPressActive } from '@core/util/useIsKeyPressActive';
import EmptyStateFolderGraphic from '@design/empty-state-folder.svg';
import {
  type EntityData,
  EntitySelectionToolbar,
  ListEntity,
  ListLayoutProvider,
} from '@entity';
import { entityFindText } from '@entity/extractors/entity-title';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, EmptyStatePanel } from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  Match,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { Virtualizer, type VirtualizerHandle } from 'virtua/solid';
import { useDriveView } from '../context/drive-context';
import { driveShareProvenanceLabel } from '../core/drive-share-provenance';

export function DriveList() {
  const {
    state,
    source,
    list: listState,
    actions,
    shareProvenance,
  } = useDriveView();
  const sharedTab = () => {
    const location = state.value().location;
    return location.kind === 'tab' && location.tab === 'shared';
  };
  const shareLabel = (entity: EntityData) =>
    sharedTab()
      ? driveShareProvenanceLabel(shareProvenance?.get(entity))
      : undefined;

  const panel = useSplitPanelOrThrow();

  const { isKeypressActive } = useIsKeyPressActive();

  const list = listState.controller;

  const hasFilters = () => {
    if (state.value().scope !== 'default') return true;

    return Object.values(state.value().facets).some((ids) => ids.length > 0);
  };

  const isSearching = () => state.value().search.trim().length > 0;

  const rowElementId = (key: string | undefined) => {
    if (!key) return undefined;

    return `drive-${panel.handle.id}-${key}`;
  };

  const timestamp = (entity: EntityData) => {
    const { location, sort } = state.value();
    if (location.kind === 'tab' && location.tab === 'recent')
      return entity.touchedAt;
    if (entity.sortTs) return entity.sortTs;
    if (sort === 'viewed_at') return entity.viewedAt;
    if (sort === 'created_at') return entity.createdAt;

    return entity.updatedAt;
  };

  const [grid, setGrid] = createSignal<HTMLDivElement>();

  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  createScrollTopFade(viewport);

  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  // Rows above the virtualized ones (the tutorial row) shift its item offsets.
  const [listStart, setListStart] = createSignal<HTMLDivElement>();
  const listStartSize = createElementSize(listStart);

  const forceEmptyState = useDebugSetting(
    DEBUG_SETTING_KEYS.FORCE_EMPTY_STATES
  );

  const selected = createMemo(() =>
    list.selection.items().map((row) => row.entity)
  );

  const viewedFolderId = () => {
    const { location } = state.value();
    return location.kind === 'folder' ? (location.id ?? undefined) : undefined;
  };

  const actionContext = () =>
    resolveEntityActionViewContext({
      activeListView: 'documents',
      activeTab: 'all',
    });

  const restoreListFocus = () => grid()?.focus();

  const actionState = toEntityActionListState({
    controller: list,

    getEntity: (row) => row.entity,

    onFocus: (target) => {
      if (target)
        virtualizer()?.scrollToIndex(target.index, { align: 'nearest' });

      grid()?.focus();
    },

    restoreFocus: restoreListFocus,
  });

  async function loadMore() {
    try {
      await source.loadMore();
    } catch {
      // The source retains the error for the inline retry UI.
    }
  }

  function checkNearEnd() {
    if (forceEmptyState() || source.error()) return;
    if (source.isLoading() || source.isFetching() || !source.hasMore()) return;

    const container = viewport();

    if (!container || container.clientHeight === 0) return;

    const distance =
      container.scrollHeight - container.scrollTop - container.clientHeight;

    if (distance < 300) fireAndForget(loadMore(), 'drive-view');
  }

  const viewportSize = createElementSize(viewport);

  createEffect(() => {
    source.items();
    source.isFetching();
    viewportSize.height;

    // A filtered page may be too short to produce a scroll event.
    const frame = requestAnimationFrame(checkNearEnd);

    onCleanup(() => cancelAnimationFrame(frame));
  });

  async function refresh() {
    shareProvenance?.refresh();
    try {
      await source.refresh();
    } catch {
      toast.failure('Files couldn’t be loaded. Try again.');
    }
  }

  const interactions = useListInteractions({
    controller: list,
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    scrollHandle: virtualizer,
    element: grid,
    navigation: {
      onNavigate: (event) => {
        if (event.kind !== 'move' || event.direction !== 1) return;
        if (source.error()) return;

        if (!event.result || list.items.count() - event.result.index <= 4) {
          fireAndForget(loadMore(), 'drive-view');
        }
      },
    },

    activation: {
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),

      alternateDescription: 'Open in new split',
    },
  });

  // Cmd+F finds within the loaded files wherever the header's search takes
  // the key (not inside a folder); Enter pages the list as scrolling would.
  const find = createListFindController({
    viewKind: 'drive',
    rows: source.items,
    keyOf: (row) => row.id,
    textOf: (row) => entityFindText(row.entity),
    root: viewport,
    scrollToIndex: (index) =>
      virtualizer()?.scrollToIndex(index, { align: 'center' }),
    firstVisibleIndex: () => {
      const handle = virtualizer();
      return handle?.findItemIndex(handle.scrollOffset);
    },
    paging: {
      hasMore: () => source.hasMore() && !source.error(),
      loadMore,
    },
    searchInList: (text) => {
      state.setSearch(text);
      runHotkeyCommand(panel.splitHotkeyScope, TOKENS.soup.searchList);
    },
    fallbackFocus: () => grid()?.focus({ preventScroll: true }),
  });
  useListFindHotkeys({
    scopeId: panel.splitHotkeyScope,
    find,
    enabled: () => panel.isPanelActive() && !state.projectId(),
  });

  useEntityActionHotkeys({
    scopeId: panel.splitHotkeyScope,
    list: actionState,
    selectedEntities: selected,

    focusedEntity: () => list.focus.item()?.entity,

    restoreFocus: restoreListFocus,

    viewContext: actionContext,
    splitHandle: panel.handle,
    condition: panel.isPanelActive,
  });

  onMount(() => {
    if (!panel.isPanelActive() || isTouchDevice()) return;

    const active = document.activeElement;

    if (
      active instanceof HTMLElement &&
      (active.isContentEditable || active.matches('input, textarea'))
    )
      return;

    grid()?.focus({ preventScroll: true });
  });

  // Reconcile the imperative keyboard focus anchor after results change.
  createEffect(() => {
    source.items();

    if (source.isLoading() || list.focus.result()) return;

    if (
      list.focus.restore(list.focus.requestedKey(), {
        retainUnavailable: false,
      })
    )
      return;

    if (isTouchDevice()) return;

    list.focus.first({ reason: 'restore' });
  });

  createEffect(
    on(listState.scrollOffset, (offset) => {
      const handle = virtualizer();

      if (handle && handle.scrollOffset !== offset) handle.scrollTo(offset);
    })
  );

  const featuredCount = createMemo(() => {
    const ids = new Set(source.featuredIds());

    return source.items().filter((row) => ids.has(row.entity.id)).length;
  });

  const showError = () => !!source.error() && !source.hasData();

  const folderIsEmpty = () => {
    if (!state.projectId() || isSearching()) return false;
    if (hasFilters() || source.hasMore()) return false;

    return true;
  };

  const emptyMessage = () => {
    if (source.error()) return 'More files couldn’t be loaded.';
    if (source.hasMore()) return 'Looking for matching files…';
    if (isSearching()) return 'No files match this search.';

    return 'No files in this view.';
  };

  return (
    <MaybeSoupEntityActionDrawerManager>
      <StaticMarkdownContext>
        <div
          ref={setGrid}
          role="grid"
          aria-label="Drive files"
          aria-multiselectable="true"
          aria-activedescendant={rowElementId(list.focus.key())}
          tabIndex={0}
          class="@container/u-list relative flex size-full min-h-0 min-w-0 flex-col overflow-hidden outline-none"
        >
          <Show when={find.isOpen()}>
            <ListFindBar controller={find} listName={t('nav.drive')} />
          </Show>
          <ListLayoutProvider ref={grid}>
            <Switch>
              <Match when={!forceEmptyState() && showError()}>
                <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 text-sm text-ink-muted">
                  <span>Files couldn’t be loaded.</span>
                  <Button
                    variant="secondary"
                    onClick={() => fireAndForget(refresh(), 'drive-view')}
                  >
                    Try again
                  </Button>
                </div>
              </Match>
              <Match
                when={
                  !forceEmptyState() &&
                  source.isLoading() &&
                  source.items().length === 0
                }
              >
                <div
                  role="status"
                  class="grid min-h-0 flex-1 place-items-center text-ink-muted"
                >
                  <SpinnerIcon
                    aria-hidden={false}
                    aria-label="Loading files"
                    class="size-5 animate-spin"
                  />
                </div>
              </Match>
              <Match when={forceEmptyState() || source.items().length === 0}>
                <Show
                  when={folderIsEmpty()}
                  fallback={
                    <div
                      ref={setViewport}
                      class="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 text-sm text-ink-muted"
                    >
                      <span>{emptyMessage()}</span>
                      <Show when={source.error()}>
                        <Button
                          variant="secondary"
                          onClick={() => fireAndForget(refresh(), 'drive-view')}
                        >
                          Try again
                        </Button>
                      </Show>
                      <Show when={hasFilters()}>
                        <Button
                          variant="secondary"
                          onClick={state.clearFilters}
                        >
                          Clear filters
                        </Button>
                      </Show>
                      <Show when={!forceEmptyState() && source.hasMore()}>
                        <Button
                          variant="secondary"
                          disabled={source.isFetching()}
                          onClick={() =>
                            fireAndForget(loadMore(), 'drive-view')
                          }
                        >
                          Search more results
                        </Button>
                      </Show>
                    </div>
                  }
                >
                  <EmptyStatePanel
                    centered
                    graphic={EmptyStateFolderGraphic}
                    title="This folder is empty"
                    description="Create something new or drop files here to add them to this folder."
                    primaryAction={{
                      label: 'Back to Drive',
                      icon: ArrowLeftIcon,
                      onClick: () => state.selectFolder(null),
                    }}
                  />
                </Show>
              </Match>
              <Match when={true}>
                <div
                  ref={setViewport}
                  // `soup-list` lets the tutorial row above the rows quiet
                  // the cursor row while it is hovered (TutorialEntries.css).
                  class="soup-list min-h-0 flex-1 overflow-auto overscroll-none"
                >
                  {/* Outside the virtualized rows, so list focus skips it. */}
                  <div ref={setListStart}>
                    <div
                      aria-hidden
                      class="h-0 touch:h-(--mobile-content-inset-top)"
                    />
                    <Show when={state.value().location.kind === 'tab'}>
                      <TutorialRow tutorial="drive" />
                    </Show>
                  </div>
                  <Suspense>
                    <Virtualizer
                      ref={(handle) => {
                        setVirtualizer(handle);
                        handle?.scrollTo(listState.scrollOffset());
                      }}
                      data={source.items()}
                      scrollRef={viewport()}
                      startMargin={listStartSize.height ?? 0}
                      bufferSize={240}
                      itemSize={44}
                      keepMounted={
                        list.focus.index() >= 0
                          ? [list.focus.index()]
                          : undefined
                      }
                      onScroll={(offset) => {
                        listState.setScrollOffset(offset);
                        checkNearEnd();
                      }}
                    >
                      {(row, index) => (
                        <div>
                          <Show
                            when={
                              featuredCount() > 0 &&
                              (index() === 0 || index() === featuredCount())
                            }
                          >
                            <div class="px-3 py-2 text-xs font-semibold text-ink-muted">
                              {index() === 0
                                ? 'Featured Results'
                                : 'More Results'}
                            </div>
                          </Show>
                          <div
                            id={rowElementId(row.id)}
                            data-list-find-key={row.id}
                            role="row"
                            aria-selected={list.selection.isSelected(row.id)}
                          >
                            <div role="gridcell">
                              <SoupEntityContextMenu
                                entity={row.entity}
                                list={actionState}
                                selectedEntities={selected}
                                viewContext={actionContext()}
                                viewedProjectId={viewedFolderId()}
                                onOpenChange={(open) => {
                                  if (!open) return;

                                  list.focus.set(row.id, {
                                    reason: 'pointer',
                                    force: true,
                                  });

                                  list.selection.setAnchor(row.id);
                                }}
                              >
                                <ListEntity
                                  entity={row.entity}
                                  showCalendarAttendance
                                  deferInteractions={source.deferInteractions()}
                                  timestamp={timestamp(row.entity)}
                                  titleTrailing={
                                    <Show when={shareLabel(row.entity)}>
                                      {(label) => (
                                        <span class="min-w-0 shrink truncate font-normal text-ink-extra-muted">
                                          {label()}
                                        </span>
                                      )}
                                    </Show>
                                  }
                                  highlighted={list.focus.key() === row.id}
                                  checked={list.selection.isSelected(row.id)}
                                  onMouseMove={() => {
                                    if (isKeypressActive()) return;
                                    list.focus.set(row.id, { reason: 'hover' });
                                  }}
                                  onFilterByTag={(id) => state.setTags([id])}
                                  onChecked={(checked, shiftKey) =>
                                    interactions.selection.set(
                                      row.id,
                                      checked,
                                      { range: shiftKey }
                                    )
                                  }
                                  onClick={(event) => {
                                    if (
                                      event.metaKey ||
                                      event.ctrlKey ||
                                      (isTouchDevice() &&
                                        list.selection.count() > 0)
                                    ) {
                                      interactions.selection.toggle(row.id);

                                      return;
                                    }

                                    list.activate.key(row.id, {
                                      reason: 'pointer',
                                      metadata: { event },
                                    });
                                  }}
                                  onProjectClick={(project, event) =>
                                    actions.openEntity(project, event)
                                  }
                                  onContentHitClick={(event, location) =>
                                    actions.openEntity(
                                      row.entity,
                                      event,
                                      location
                                    )
                                  }
                                />
                              </SoupEntityContextMenu>
                            </div>
                          </div>
                          <Show when={index() === source.items().length - 1}>
                            <Show when={source.isLoadingMore()}>
                              <div
                                role="status"
                                class="flex items-center gap-2 p-3 text-xs text-ink-muted"
                              >
                                <SpinnerIcon class="size-3 animate-spin" />
                                Loading more…
                              </div>
                            </Show>
                            <Show when={source.error()}>
                              <div
                                role="alert"
                                class="flex items-center gap-2 p-3 text-xs text-ink-muted"
                              >
                                More files couldn’t be loaded.
                                <Button
                                  variant="secondary"
                                  onClick={() =>
                                    fireAndForget(loadMore(), 'drive-view')
                                  }
                                >
                                  Try again
                                </Button>
                              </div>
                            </Show>
                            <div class="h-15" />
                          </Show>
                        </div>
                      )}
                    </Virtualizer>
                  </Suspense>
                </div>
              </Match>
            </Switch>
            <Show
              when={
                isSearching() && source.isFetching() && !source.isLoadingMore()
              }
            >
              <div
                role="status"
                class="pointer-events-none absolute bottom-3 right-3 text-xs text-ink-muted"
              >
                Searching…
              </div>
            </Show>
            <Show when={selected().length > 0}>
              <EntitySelectionToolbar
                selected={selected()}
                onClear={interactions.selection.clear}
                list={grid}
                analyticsSource="drive_view_selection_toolbar"
              />
            </Show>
          </ListLayoutProvider>
        </div>
      </StaticMarkdownContext>
    </MaybeSoupEntityActionDrawerManager>
  );
}
