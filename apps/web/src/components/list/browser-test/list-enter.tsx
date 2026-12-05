import '@fontsource-variable/inter';
import '@app/index.css';
import {
  createListController,
  useListInteractions,
} from '@app/components/list';
import { ListColumnHeader } from '@app/components/list/ListColumnHeader';
import { MultiSelectCheckbox } from '@app/features/entity/components/MultiSelectCheckbox';
import { EntitySelectionToolbarModal } from '@app/features/entity/EntitySelectionToolbarModal';
import { registerHomeComposerEnter } from '@app/features/home/home-composer-enter';
import {
  createKeyboardReturn,
  useSoupViewHotkeys,
} from '@app/features/next-soup/soup-view/use-soup-view-hotkeys';
import {
  type ProjectsContext,
  ProjectsProvider,
} from '@app/features/projects/context/projects-context';
import { createProjectCollection } from '@app/features/projects/primitives/project-collection';
import { ProjectsList } from '@app/features/projects/views/projects-list';
import { TaskListContinuationRow } from '@app/features/tasks-view/components/task-list/TaskListContinuationRow';
import {
  TutorialPillView,
  TutorialRowView,
  TutorialSidebarItemView,
} from '@app/features/video-tutorials/components/TutorialEntries';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { GlobalAppStateProvider } from '@components/app/GlobalAppState';
import {
  attachGlobalDOMScope,
  registerHotkey,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import type { BlockOrchestrator } from '@core/orchestrator';
import type { NotificationSource } from '@notifications';
import { Button } from '@ui';
import { createSignal, For, type JSX, type ParentProps, Show } from 'solid-js';
import { render } from 'solid-js/web';

const ITEMS = ['Budget 2026', 'Hiring plan', 'Roadmap'];

const [opened, setOpened] = createSignal('');
const [tutorial, setTutorial] = createSignal('');
const [pressed, setPressed] = createSignal('');
const [sorted, setSorted] = createSignal('');
const [checked, setChecked] = createSignal<string[]>([]);

function toggleChecked(name: string, on: boolean) {
  setChecked((current) =>
    on ? [...current, name] : current.filter((item) => item !== name)
  );
}

const tutorialProps = {
  title: 'Learn how to use Macro Lists',
  snippet: 'Find every item',
  length: '1:15',
  onOpen: () => setTutorial('playing'),
  onDismiss: () => setTutorial('dismissed'),
};

/** The app's selection toolbar over the checked rows, while any are checked. */
function SelectionToolbar(props: { list: () => HTMLElement | undefined }) {
  return (
    <Show when={checked().length > 0}>
      <EntitySelectionToolbarModal
        selectedCount={checked().length}
        onClose={() => setChecked([])}
        list={props.list}
      />
    </Show>
  );
}

/** A pane control that records its own click, as a tab or Filter would. */
function PaneButton(props: { name: string }) {
  return (
    <Button variant="secondary" onClick={() => setPressed(props.name)}>
      {props.name}
    </Button>
  );
}

const PARAMS = new URLSearchParams(location.search);

/**
 * A list over the real controller and hotkey engine, highlighting its first
 * item. `element` is the list's own element, as the app's lists pass it;
 * without it the list keeps the keys it had before. With `?hold`, a move is
 * held, as Tasks holds one at a group's last task while its next page loads.
 */
function useFixtureList(
  scopeId: string,
  element?: () => HTMLElement | undefined
) {
  const list = createListController<{ id: string }, { newSplit: boolean }>({
    items: () => ITEMS.map((id) => ({ id })),
    getKey: (item) => item.id,
    onActivate: (activation) =>
      setOpened(
        activation.metadata?.newSplit
          ? `${activation.key} in a new split`
          : activation.key
      ),
  });
  list.focus.set(ITEMS[0]);
  useListInteractions({
    controller: list,
    scopeId,
    scrollHandle: () => undefined,
    ...(element ? { element } : {}),
    navigation: { onBeforeMove: () => !PARAMS.has('hold') },
    activation: {
      createMetadata: (intent) => ({ newSplit: intent === 'alternate' }),
    },
  });
  return list;
}

/**
 * Grid rows that take the highlight under the pointer, as Tasks' do, with a
 * selection checkbox where the app's desktop rows have one (Tasks, not Home).
 */
function GridRows(props: {
  list: ReturnType<typeof useFixtureList>;
  checkbox?: boolean;
}) {
  return (
    <For each={ITEMS}>
      {(name) => (
        <div
          id={name}
          role="row"
          class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm"
          classList={{ 'bg-hover': props.list.focus.key() === name }}
          onMouseMove={() => props.list.focus.set(name)}
        >
          <Show when={props.checkbox}>
            <div role="gridcell" class="size-5">
              <MultiSelectCheckbox
                checked={checked().includes(name)}
                onChecked={(on) => toggleChecked(name, on)}
              />
            </div>
          </Show>
          <div role="gridcell">{name}</div>
        </div>
      )}
    </For>
  );
}

/**
 * Tasks: a sidebar view, then the grid holding the column header row, the
 * tutorial row above the tasks, the task rows, and a group's row that failed
 * to load more.
 */
function TasksPane(props: { scopeId: string }) {
  const [grid, setGrid] = createSignal<HTMLDivElement>();
  const list = useFixtureList(props.scopeId, grid);
  return (
    <>
      <PaneButton name="All tasks" />
      <div
        ref={setGrid}
        role="grid"
        aria-label="Tasks"
        aria-activedescendant={list.focus.key()}
        tabIndex={0}
        class="flex flex-col gap-2 outline-none"
      >
        <div role="row" class="grid grid-cols-[1fr] text-xs">
          <ListColumnHeader
            label="Task"
            area="title"
            onClick={() => setSorted('Task')}
          />
        </div>
        <TutorialRowView {...tutorialProps} />
        <GridRows list={list} checkbox />
        <TaskListContinuationRow
          id="more-tasks"
          columnCount={2}
          isLoading={false}
          failed
          onLoad={() => setPressed('Retry')}
        />
      </div>
      <SelectionToolbar list={grid} />
    </>
  );
}

/**
 * The highlighted item open beside the list, with a key of its own (an email
 * thread's n) and a button of its own: a click on either puts the keyboard on
 * it, inside the pane.
 */
function Preview() {
  const [attach, scopeId] = useHotkeyDOMScope('preview');
  registerHotkey({
    hotkey: 'n',
    scopeId,
    description: 'Next message',
    keyDownHandler: () => {
      setPressed('Next message');
      return true;
    },
  });
  return (
    <section
      ref={attach}
      aria-label="Preview"
      tabIndex={-1}
      class="rounded-lg p-3 outline-none"
    >
      <p>Three messages in this thread</p>
      <PaneButton name="Reply" />
    </section>
  );
}

/**
 * Home: Filter beside the grid; the sidebar tutorial sits above its rows, and
 * the highlighted item is open beside them.
 */
function HomePane(props: { scopeId: string }) {
  const [grid, setGrid] = createSignal<HTMLDivElement>();
  const list = useFixtureList(props.scopeId, grid);
  return (
    <>
      <PaneButton name="Filter Home" />
      <div
        ref={setGrid}
        role="grid"
        aria-label="Home"
        aria-activedescendant={list.focus.key()}
        tabIndex={0}
        class="flex flex-col gap-2 outline-none"
      >
        <TutorialSidebarItemView {...tutorialProps} />
        <GridRows list={list} />
      </div>
      <Preview />
    </>
  );
}

/**
 * Home's start screen: Filter and Search beside the grid, the sidebar tutorial
 * above its rows, and the chat composer where a preview would open, which
 * takes Enter from the rest of the screen through Home's own key. The Start
 * region stands in for the split itself, where focus rests between controls.
 */
function HomeStartPane(props: { scopeId: string }) {
  const [grid, setGrid] = createSignal<HTMLDivElement>();
  const list = useFixtureList(props.scopeId, grid);
  let chat: HTMLDivElement | undefined;
  registerHomeComposerEnter(props.scopeId, () => chat?.focus());
  return (
    <>
      <PaneButton name="Filter Home" />
      <PaneButton name="Search Home" />
      <div
        ref={setGrid}
        role="grid"
        aria-label="Home"
        aria-activedescendant={list.focus.key()}
        tabIndex={0}
        class="flex flex-col gap-2 outline-none"
      >
        <TutorialSidebarItemView {...tutorialProps} />
        <GridRows list={list} />
      </div>
      <section
        aria-label="Start"
        tabIndex={-1}
        class="flex flex-col gap-2 rounded-lg p-3 outline-none"
      >
        <p>What should we get done in Macro?</p>
        <div
          ref={chat}
          role="textbox"
          aria-label="Chat"
          contentEditable
          class="min-h-8 rounded-md border border-edge px-2 py-1 text-sm"
        />
      </section>
    </>
  );
}

/**
 * Chat: a tree whose rows are buttons, and the empty conversation beside it
 * with the tutorial pill and a header control.
 */
function ChatPane(props: { scopeId: string }) {
  const [tree, setTree] = createSignal<HTMLDivElement>();
  const list = useFixtureList(props.scopeId, tree);
  return (
    <>
      <div
        ref={setTree}
        role="tree"
        aria-label="Conversations"
        aria-activedescendant={list.focus.key()}
        tabIndex={-1}
        class="flex flex-col gap-1 outline-none"
      >
        <For each={ITEMS}>
          {(name) => (
            <button
              id={name}
              type="button"
              role="treeitem"
              tabIndex={-1}
              class="rounded-md px-2 py-1 text-left text-sm"
              classList={{ 'bg-hover': list.focus.key() === name }}
              onClick={() => setPressed(`row ${name}`)}
            >
              {name}
            </button>
          )}
        </For>
      </div>
      <section aria-label="Conversation" class="flex flex-col gap-2">
        <PaneButton name="Call" />
        <TutorialPillView {...tutorialProps} />
      </section>
    </>
  );
}

/**
 * Reviews: a focusable group holding the tutorial row, then a list whose
 * items are button rows with a selection checkbox, which take the highlight
 * when anything in them takes focus.
 */
function ReviewsPane(props: { scopeId: string }) {
  const [group, setGroup] = createSignal<HTMLDivElement>();
  const list = useFixtureList(props.scopeId, group);
  return (
    <>
      <PaneButton name="Filter reviews" />
      <div
        ref={setGroup}
        role="group"
        aria-label="Pull requests"
        tabIndex={0}
        class="flex flex-col gap-2 outline-none"
      >
        <div>
          <TutorialRowView {...tutorialProps} />
        </div>
        <ul aria-label="Pull requests">
          <For each={ITEMS}>
            {(name) => (
              <li>
                <div
                  role="button"
                  tabIndex={0}
                  aria-label={name}
                  class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm"
                  classList={{ 'bg-hover': list.focus.key() === name }}
                  onFocusIn={() => list.focus.set(name)}
                >
                  <MultiSelectCheckbox
                    checked={checked().includes(name)}
                    onChecked={(on) => toggleChecked(name, on)}
                  />
                  {name}
                </div>
              </li>
            )}
          </For>
        </ul>
      </div>
    </>
  );
}

/** A list that doesn't pass its element keeps Enter over every control. */
function PlainPane(props: { scopeId: string }) {
  const list = useFixtureList(props.scopeId);
  return (
    <>
      <PaneButton name="Filter" />
      <div
        role="grid"
        aria-label="Items"
        aria-activedescendant={list.focus.key()}
        tabIndex={0}
        class="flex flex-col gap-2 outline-none"
      >
        <GridRows list={list} />
      </div>
    </>
  );
}

type SoupHotkeys = Parameters<typeof useSoupViewHotkeys>[0];

/**
 * A list on the Soup list keys (CRM Companies, Calls), with a document
 * highlighted: its filter bar and selection toolbar beside the rows, a row
 * with its checkbox and a reminder button, the tutorial row that leads the
 * rows, and the tutorial pill and sidebar item beside them.
 */
function SoupPane(props: { scopeId: string }) {
  const [view, setView] = createSignal<HTMLElement>();
  const [rows, setRows] = createSignal<HTMLElement>();
  useSoupViewHotkeys({
    scopeId: props.scopeId,
    soup: {
      navigate: { toFirst: () => ({ index: 0 }), toLast: () => ({ index: 0 }) },
      focus: {
        id: () => ITEMS[0],
        row: () => ({ getIsGrouped: () => false, getIsLoadMore: () => false }),
        item: () => ({ type: 'document', id: ITEMS[0] }),
      },
      selection: {
        count: () => checked().length,
        clear: () => setChecked([]),
      },
    } as unknown as SoupHotkeys['soup'],
    splitHandle: {
      content: () => ({ id: 'companies' }),
      isSpotLight: () => false,
    } as unknown as SoupHotkeys['splitHandle'],
    virtualizerHandle: () => undefined,
    currentView: () => 'companies',
    fetchNextGroupPage: async () => {},
    onOpenEntity: (entity) => {
      setOpened(entity.id);
      return true;
    },
    rows,
    bringKeyboardIn: createKeyboardReturn(view, rows),
  });
  return (
    <>
      <div class="flex gap-2">
        <PaneButton name="Filter" />
        <PaneButton name="Sort" />
      </div>
      <div role="toolbar" aria-label="Selection" class="flex gap-2">
        <PaneButton name="Actions" />
        <PaneButton name="Clear" />
      </div>
      <TutorialPillView {...tutorialProps} title="Learn how to use Macro CRM" />
      <TutorialSidebarItemView
        {...tutorialProps}
        title="Learn how to use Macro Calls"
      />
      <div ref={setView} tabIndex={-1} data-testid="soup-view">
        <div ref={setRows} role="grid" aria-label="Companies" tabIndex={0}>
          <TutorialRowView
            {...tutorialProps}
            title="Learn how to use Macro Docs"
          />
          <div class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm">
            <MultiSelectCheckbox
              checked={checked().includes(ITEMS[0])}
              onChecked={(on) => toggleChecked(ITEMS[0], on)}
            />
            {ITEMS[0]}
            <button
              type="button"
              data-reminder-action
              onClick={() => setPressed('Remind me')}
            >
              Remind me
            </button>
          </div>
        </div>
      </div>
      <SelectionToolbar list={view} />
    </>
  );
}

const unused = (): never => {
  throw new Error('Not used by the fixture');
};

/** Projects named like the other lists' items, held in memory; with `?more`, more are still to load. */
const PROJECTS_CONTEXT: ProjectsContext = {
  userId: () => 'viewer',
  createCollectionSource: () => ({
    rows: () =>
      ITEMS.map((name) => ({
        project: { id: name, name, updatedAt: '', access: 'owner' as const },
        properties: [],
      })),
    loading: () => false,
    error: () => undefined,
    hasMore: () => PARAMS.has('more'),
    loadingMore: () => false,
    loadMore: async () => {},
    refresh: async () => {},
  }),
  createProjectSource: unused,
  createProjectIdentitySource: unused,
  createPropertyDefinitionsSource: () => ({
    properties: () => [],
    loading: () => false,
    error: () => undefined,
  }),
  createCommands: () => ({
    createTask: unused,
    pending: () => false,
    create: unused,
    rename: unused,
    setMembers: unused,
    assignTasks: unused,
    delete: unused,
    deleteMany: unused,
    saveProperty: unused,
    saveProperties: unused,
  }),
};

/**
 * The real Projects list, under a header's Sort, with its rows, keyboard and
 * the selection toolbar it shows.
 */
function ProjectsPane(props: { scopeId: string }) {
  const collection = createProjectCollection({
    createSource: PROJECTS_CONTEXT.createCollectionSource,
    userId: PROJECTS_CONTEXT.userId,
    onOpen: setOpened,
    initialState: {
      search: '',
      status: '',
      priority: '',
      dueBefore: '',
      dueAfter: '',
      mine: false,
      sort: 'updated',
      groupBy: 'none',
      scrollOffset: 0,
      collapsedGroupIds: [],
    },
  });
  return (
    <ProjectsProvider context={PROJECTS_CONTEXT}>
      <PaneButton name="Sort" />
      <div class="flex h-64 flex-col">
        <ProjectsList
          collection={collection}
          commands={PROJECTS_CONTEXT.createCommands()}
          definitions={() => []}
          scopeId={props.scopeId}
          isActive={() => true}
          onOpen={setOpened}
          canOpenInNewSplit={() => true}
          onCopyLink={unused}
          onCopyId={unused}
          loadingContent={null}
          errorContent={null}
          emptyContent={null}
        />
      </div>
    </ProjectsProvider>
  );
}

const PANES: Record<string, (props: { scopeId: string }) => JSX.Element> = {
  tasks: TasksPane,
  home: HomePane,
  'home-start': HomeStartPane,
  chat: ChatPane,
  reviews: ReviewsPane,
  plain: PlainPane,
  soup: SoupPane,
  projects: ProjectsPane,
};

function Providers(props: ParentProps) {
  return (
    <AnalyticsContextProvider>
      <GlobalAppStateProvider
        notificationSource={{} as NotificationSource}
        blockOrchestrator={{} as BlockOrchestrator}
      >
        {props.children}
      </GlobalAppStateProvider>
    </AnalyticsContextProvider>
  );
}

/**
 * The pane named by `?list=`, over the app's hotkey engine, in a split panel
 * that holds the selection toolbar as the app's does. Escape clears the
 * checked rows, as the lists' own Escape clears a selection.
 */
function Fixture() {
  useHotKeyRoot();
  const [attachPane, scopeId] = useHotkeyDOMScope('pane');
  registerHotkey({
    hotkey: 'escape',
    scopeId,
    description: 'Clear selection',
    condition: () => checked().length > 0,
    keyDownHandler: () => {
      setChecked([]);
      return true;
    },
  });
  const Pane = PANES[PARAMS.get('list') ?? ''];
  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      class="min-h-screen bg-page p-8 text-ink"
    >
      <div
        ref={attachPane}
        data-split-panel
        class="relative flex flex-col gap-3 rounded-xl bg-panel p-4 pb-32"
      >
        {Pane ? <Pane scopeId={scopeId} /> : null}
        <dl class="text-xs text-ink-muted">
          <dt>Opened</dt>
          <dd data-testid="opened">{opened()}</dd>
          <dt>Tutorial</dt>
          <dd data-testid="tutorial">{tutorial()}</dd>
          <dt>Pressed</dt>
          <dd data-testid="pressed">{pressed()}</dd>
          <dt>Sorted</dt>
          <dd data-testid="sorted">{sorted()}</dd>
          <dt>Checked</dt>
          <dd data-testid="checked">{checked().join(',')}</dd>
        </dl>
      </div>
    </div>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <Providers>
        <Fixture />
      </Providers>
    ),
    root
  );
