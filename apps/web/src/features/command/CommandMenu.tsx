import { isListViewID } from '@app/constants/list-views';
import { useCrmContactDiscovery } from '@app/features/crm/record-adapter';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import {
  beginInteraction,
  TraceFlow,
  usePending,
} from '@app/observability/flow';
import {
  githubExternalUrl,
  openGithubPullRequestsOnGithub,
} from '@app/preferences/github-pull-request-open';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import {
  canOpenInNewTab,
  openInNewTab,
} from '@components/app/tab-layout/open-in-new-tab';
import { USE_MACRO_PR_SUMMARY_BLOCK } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { getActiveCommandsFromScope } from '@core/hotkey/getCommands';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import {
  hotkeyScopeTree,
  setActiveScope,
  setPressedKeys,
} from '@core/hotkey/state';
import { TOKENS } from '@core/hotkey/tokens';
import type { HotkeyCommand, RegisterHotkeyReturn } from '@core/hotkey/types';
import { runCommand } from '@core/hotkey/utils';
import { flushableDebouncedDependent } from '@core/util/debounce';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { createSelectionAnchor } from '@core/util/selection-anchor';
import { type EntityData, isGithubPrEntity } from '@entity';
import { EntitySelectionBadge } from '@entity/components/EntitySelectionBadge';
import Macro from '@icon/macro-logo.svg';
import ArrowLeft from '@icon/system/regular/arrow-left.svg';
import { useDatabaseDiscoverySync } from '@queries/storage/databases';
import {
  Badge,
  CommandMenuHotkeyHint,
  CommandMenuSearchInput,
  CommandMenuShell,
  cn,
  createCommandListController,
  Dialog,
  Hotkey,
  Skeleton,
  Tabs,
} from '@ui';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  type JSX,
  Match,
  on,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import type { InputLayoutParts } from '../universal-input/context/capabilities';
import { useUniversalInputEnabled } from '../universal-input/use-universal-input';
import { actOnCurrentSelection } from './act-on-current-selection';
import { commandSearchResultKey } from './contact-items';
import { defaultCommandResultIndex } from './core/default-result-index';
import { shouldUseUniversalInputForSearch } from './core/universal-input-mode';
import { destinationTakesKeyboard } from './destination-takes-keyboard';
import { createCommandResultOpener } from './open-command-result';
import { useCommandServiceSearch } from './queries/service-search';
import { trackCommandUsage } from './recency';
import { CommandState } from './state';
import type { CategoryFilter } from './types';
import {
  type CommandMenuItem,
  isAskAiItem,
  isCommandItem,
  isEntityItem,
  isSearchItem,
  isUserItem,
  useCommandItems,
} from './useCommandItems';
import { CommandResults } from './views/command-results';

const CATEGORIES: { id: CategoryFilter; label: string }[] = [
  {
    id: 'all',
    get label() {
      return t('commandMenu.categoryAll');
    },
  },
  {
    id: 'commands',
    get label() {
      return t('commandMenu.categoryCommands');
    },
  },
  {
    id: 'chats',
    get label() {
      return t('commandMenu.categoryAgents');
    },
  },
  {
    id: 'documents',
    get label() {
      return t('commandMenu.categoryFiles');
    },
  },
  {
    id: 'tasks',
    get label() {
      return t('commandMenu.categoryTasks');
    },
  },
  {
    id: 'projects',
    get label() {
      return t('commandMenu.categoryProjects');
    },
  },
  {
    id: 'channels',
    get label() {
      return t('commandMenu.categoryChannels');
    },
  },
  {
    id: 'dms',
    get label() {
      return t('commandMenu.categoryPeople');
    },
  },
];

const CommandUniversalInput = lazyNamed(
  () => import('../universal-input/universal-input'),
  'CommandUniversalInput'
);

export function CommandMenu() {
  const splitManager = globalSplitManager();
  const isListMode = splitManager
    ? () => isListViewID(splitManager.activeSplit()?.content().id)
    : () => true; // assume list mode

  let suppressCloseAutoFocus = false;
  let wasOpen = false;

  createEffect(() => {
    const open = CommandState.isOpen();
    if (!isListMode()) {
      CommandState.clearEntityActionEntities();
    }
    if (open) {
      CommandState.onMenuOpen();
      if (!wasOpen) {
        suppressCloseAutoFocus = false;
        CommandState.setFocusDestinationOnClose(false);
      }
    } else {
      CommandState.onMenuClose();
    }
    wasOpen = open;
  });

  const handleSelect = (item: CommandMenuItem) => {
    const opensPrInApp =
      isEntityItem(item) &&
      isGithubPrEntity(item.data) &&
      USE_MACRO_PR_SUMMARY_BLOCK &&
      !(
        openGithubPullRequestsOnGithub() &&
        githubExternalUrl(item.data.metadata.url)
      );
    CommandState.setFocusDestinationOnClose(
      isEntityItem(item) &&
        (item.bucket === 'initiative' ||
          opensPrInApp ||
          item.data.type !== 'foreign')
    );
    if (
      destinationTakesKeyboard(item) ||
      isAskAiItem(item) ||
      isUserItem(item) ||
      item.kind === 'new-project' ||
      (isCommandItem(item) &&
        item.data.hotkeyToken === TOKENS.global.createCommand)
    )
      suppressCloseAutoFocus = true;
  };

  return (
    <Dialog
      class="[&>[data-command-menu]>[data-layer]>[data-surface]]:border-0! [&>[data-command-menu]>[data-layer]>[data-surface]]:bg-transparent [&>[data-command-menu]>[data-layer]>[data-surface]]:rounded-[24px]"
      // A click outside or Escape the menu's keys left to the dialog keeps
      // what was typed for the next opening.
      onOpenChange={(open) =>
        open ? CommandState.setIsOpen(true) : CommandState.dismiss()
      }
      onCloseAutoFocus={(e) => {
        if (suppressCloseAutoFocus || CommandState.focusDestinationOnClose()) {
          e.preventDefault();
          suppressCloseAutoFocus = false;
        }
        if (CommandState.focusDestinationOnClose()) {
          globalSplitManager()?.returnFocus();
          CommandState.setFocusDestinationOnClose(false);
        }
      }}
      open={CommandState.isOpen()}
    >
      <TraceFlow
        name="quick_access.results"
        key={CommandState.query}
        attributes={{ 'search.query_length': CommandState.query().length }}
      >
        <CommandMenuInner
          depth={2}
          onSelect={handleSelect}
          onHint={() => {
            suppressCloseAutoFocus = true;
          }}
        />
      </TraceFlow>
    </Dialog>
  );
}

type CommandMenuInnerProps = {
  /** Override items source with custom data (e.g. sandbox entities for tutorial) */
  items?: () => CommandMenuItem[];
  /** Called when the user selects an item from the menu */
  onSelect?: (item: CommandMenuItem) => void;
  /** Called when the user takes the menu's hint (it moves focus itself). */
  onHint?: () => void;
  /**
   * When true, selecting an item only fires `onSelect` — no navigation,
   * command, or search is run. Used by the onboarding sandbox so selecting a
   * sandbox entity doesn't navigate the real app to a non-existent doc.
   */
  disableDefaultAction?: boolean;
  /** Optional class merged onto the Panel wrapper. */
  class?: string;
  /** Optional depth for the Panel wrapper. */
  depth?: 0 | 1 | 2 | 3 | 4;
};

export function CommandMenuInner(props: CommandMenuInnerProps) {
  const universalInputEnabled = useUniversalInputEnabled();
  // A dismissed draft comes back as it was left, its text selected so typing
  // replaces it.
  const restoring = CommandState.restoringDraft();
  const [expanded, setExpanded] = createSignal(
    restoring?.composer !== undefined
  );
  let selection = restoring
    ? { start: 0, end: restoring.query.length }
    : { start: 0, end: 0 };
  // Only the first composer of this opening takes the kept draft, and only for
  // the text it was kept with: cleared or closed, the composer opens again
  // afresh, even for the same text.
  let keptComposer = restoring?.composer;
  let typing = false;
  let composing = false;
  let input: HTMLTextAreaElement | undefined;
  let ready = false;
  let disposed = false;
  let loading: Promise<unknown> | undefined;
  const eligible = () =>
    universalInputEnabled() &&
    !props.items &&
    !props.disableDefaultAction &&
    !CommandState.isInCommandScope() &&
    !CommandState.isEntityActionMode();
  const promote = () => {
    if (
      !disposed &&
      ready &&
      !typing &&
      !composing &&
      input?.isConnected &&
      eligible() &&
      shouldUseUniversalInputForSearch(input.value, expanded())
    )
      setExpanded(true);
  };
  const prepareComposer = async () => {
    try {
      loading ??= CommandUniversalInput.preload();
      await loading;
      ready = true;
      promote();
    } catch {
      loading = undefined;
    }
  };
  const updateQuery = (element: HTMLTextAreaElement, isComposing: boolean) => {
    input = element;
    composing = isComposing;
    selection = {
      start: element.selectionStart ?? element.value.length,
      end: element.selectionEnd ?? element.value.length,
    };
    CommandState.setQuery(element.value);
    if (
      !composing &&
      eligible() &&
      shouldUseUniversalInputForSearch(element.value, expanded())
    ) {
      if (ready) promote();
      else fireAndForget(prepareComposer(), 'command-menu');
    }
  };
  createEffect(
    on(CommandState.isOpen, (open) => {
      if (!open) setExpanded(false);
    })
  );
  onMount(() => {
    if (eligible()) fireAndForget(prepareComposer(), 'command-menu');
  });
  onCleanup(() => {
    disposed = true;
  });
  const finish = (result?: { takesKeyboard?: boolean }) => {
    props.onHint?.();
    CommandState.close({ returnFocus: !result?.takesKeyboard });
  };
  const searchMenu = () => (
    <CommandSearchMenu
      {...props}
      onQueryInput={updateQuery}
      onQueryKeyDown={() => {
        typing = true;
      }}
      onQueryKeyUp={(element, isComposing) => {
        typing = false;
        updateQuery(element, isComposing);
      }}
    />
  );
  return (
    <div class="contents" data-command-menu>
      <Show when={expanded() && eligible()} fallback={searchMenu()}>
        {(_shown) => {
          const draft =
            keptComposer?.text === CommandState.query()
              ? keptComposer
              : undefined;
          keptComposer = undefined;
          let closeEditorMenu: ((event: KeyboardEvent) => boolean) | undefined;
          return (
            <CommandComposerMenu
              {...props}
              closeEditorMenu={(event) => closeEditorMenu?.(event) ?? false}
            >
              <Suspense
                fallback={
                  <Skeleton.Root label="Opening composer">
                    <Skeleton.Box radius="lg" class="h-20 w-full" />
                  </Skeleton.Root>
                }
              >
                <CommandUniversalInput
                  text={CommandState.query()}
                  selection={selection}
                  draft={draft}
                  onDraftChange={CommandState.setComposerDraft}
                  onSendingChange={CommandState.setComposerSending}
                  registerEscape={(close) => (closeEditorMenu = close)}
                  layout={CommandComposerLayout}
                  onTextChange={(text, edit) => {
                    CommandState.setQuery(text.trim() ? text : '');
                    // An input method starting over the selected text leaves
                    // only its placeholder, a no-break space on Firefox and
                    // Safari, until the composition ends.
                    if (!text.trim() && !edit?.composing) setExpanded(false);
                  }}
                  onComplete={finish}
                  onNavigate={() => finish()}
                />
              </Suspense>
            </CommandComposerMenu>
          );
        }}
      </Show>
    </div>
  );
}

function CommandComposerMenu(
  props: CommandMenuInnerProps & {
    children: JSX.Element;
    /** Closes the composer's open menu, if any, and says whether one closed. */
    closeEditorMenu: (event: KeyboardEvent) => boolean;
  }
) {
  // Back in the search field, there is no composer draft to keep.
  onCleanup(() => CommandState.setComposerDraft(undefined));
  const [attachHotkeys, scopeId] = useHotkeyDOMScope('command-composer');
  registerHotkey({
    scopeId,
    hotkey: 'escape',
    description: 'Close command menu',
    runWithInputFocused: true,
    hide: true,
    keyDownHandler: (event) => {
      if (event?.isComposing) return false;
      // A field's open list closes on the field's own Escape.
      if (
        event?.target instanceof Element &&
        event.target.matches('[aria-haspopup][aria-expanded="true"]')
      )
        return false;
      // This runs before the editor sees the key: its open menu closes first.
      if (event && props.closeEditorMenu(event)) return true;
      CommandState.dismiss();
      return true;
    },
  });
  return (
    <CommandMenuShell
      ref={attachHotkeys}
      depth={props.depth}
      class={props.class}
    >
      {props.children}
    </CommandMenuShell>
  );
}

function CommandMenuLogo() {
  const [multiline, setMultiline] = createSignal(false);
  let logo: HTMLSpanElement | undefined;
  onMount(() => {
    const icon = logo;
    const header = icon?.parentElement;
    const input = header?.querySelector<HTMLElement>(
      '[data-universal-input], textarea'
    );
    if (!input || !icon || !header) return;
    const measure = () => {
      // Measure at the width of the single-line layout even while the logo is
      // hidden, so revealing it cannot wrap the text and toggle it off again.
      const maxWidth = input.style.maxWidth;
      if (multiline()) {
        const gap = Number.parseFloat(getComputedStyle(header).columnGap);
        const logoWidth = Number.parseFloat(getComputedStyle(icon).width);
        input.style.maxWidth = `${input.getBoundingClientRect().width - logoWidth - gap}px`;
      }
      const style = getComputedStyle(input.firstElementChild ?? input);
      const lineHeight =
        Number.parseFloat(style.lineHeight) ||
        Number.parseFloat(style.fontSize) * 1.5;
      const padding = getComputedStyle(input);
      const textHeight =
        input.scrollHeight -
        Number.parseFloat(padding.paddingTop) -
        Number.parseFloat(padding.paddingBottom);
      const next = input.childElementCount > 1 || textHeight > lineHeight * 1.5;
      input.style.maxWidth = maxWidth;
      setMultiline(next);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(input);
    input.addEventListener('input', measure);
    measure();
    onCleanup(() => {
      observer.disconnect();
      input.removeEventListener('input', measure);
    });
  });
  return (
    <span
      ref={logo}
      data-testid="command-input-logo"
      aria-hidden="true"
      class="flex size-5 shrink-0 items-center justify-center text-accent"
      classList={{ hidden: multiline() }}
    >
      <Macro class="size-3" />
    </span>
  );
}

function CommandComposerLayout(props: InputLayoutParts) {
  return (
    <>
      <CommandMenuShell.Header>
        <CommandMenuLogo />
        {props.editor}
      </CommandMenuShell.Header>
      <CommandMenuShell.Body class="space-y-3 p-4" scroll>
        {props.fields}
        {props.result}
      </CommandMenuShell.Body>
    </>
  );
}

function CommandSearchMenu(
  props: CommandMenuInnerProps & {
    onQueryInput: (input: HTMLTextAreaElement, composing: boolean) => void;
    onQueryKeyDown: () => void;
    onQueryKeyUp: (input: HTMLTextAreaElement, composing: boolean) => void;
  }
) {
  const [commandMenuRef, setCommandMenuRef] = createSignal<HTMLDivElement>();
  let searchInput: HTMLTextAreaElement | undefined;
  /** The last category interaction began with a pointer, not a key. */
  let categoryPointer = false;

  const analytics = useAnalytics();
  const categories = () => CATEGORIES;
  const categoryFilter = () => CommandState.categoryFilter();

  const { popoverSplit } = useSplitLayout();
  const canOpenInNewSplit = () =>
    globalSplitManager()?.canAppendSplit() ?? false;

  const [attachHotkeys, hotkeyScope] = useHotkeyDOMScope('command-menu');

  const [query, flushQuery] = flushableDebouncedDependent(
    CommandState.query,
    60
  );

  useDatabaseDiscoverySync(() => !props.items && CommandState.isOpen());

  const defaultCommandItems = props.items
    ? undefined
    : useCommandItems(query, categoryFilter, {
        searchActive: CommandState.isOpen,
        contactDiscovery: useCrmContactDiscovery,
        serviceSearch: useCommandServiceSearch,
      });
  const filteredItems = props.items ?? defaultCommandItems!.items;
  const pagination = defaultCommandItems?.pagination;
  const isLoadingEntities = () =>
    defaultCommandItems?.isLoadingEntities() ?? false;
  const isSettling = () => defaultCommandItems?.isSettling() ?? false;
  usePending('quick_access.sources', isSettling);
  usePending('quick_access.debounce', () => query() !== CommandState.query());
  const trackInput = (
    event: InputEvent & { currentTarget: HTMLTextAreaElement }
  ) => {
    const interaction = beginInteraction('quick_access.input', {
      event,
      attributes: { 'search.query_length': event.currentTarget.value.length },
      onFinish: (span) =>
        span.setAttr('search.result_count', filteredItems().length),
    });
    try {
      interaction.span.run(() =>
        props.onQueryInput(event.currentTarget, event.isComposing)
      );
    } finally {
      interaction.end();
    }
  };
  const listController = createCommandListController({
    items: filteredItems,
    selectedIndex: CommandState.selectedIndex,
    setSelectedIndex: CommandState.setSelectedIndex,
  });

  createEffect(() => {
    const items = filteredItems();
    const current = CommandState.selectedIndex();
    if (current >= items.length && items.length > 0) {
      listController.setSelectedIndex(items.length - 1);
    }
  });

  const viewerId = useUserId();
  const selectionScope = createMemo(() => `${categoryFilter()}\n${query()}`);
  const anchor = createSelectionAnchor({
    items: filteredItems,
    key: (item) => commandSearchResultKey(item, viewerId()),
    scope: selectionScope,
    selectedIndex: CommandState.selectedIndex,
    setSelectedIndex: (index) =>
      listController.setSelectedIndex(index, { scrollIntoView: true }),
  });
  const selectFromPointer = (index: number) => {
    listController.setSelectedIndexFromPointer(index);
    anchor.hold();
  };

  // Skip past the search row only onto a real result — when the query has
  // no results the rows below are fallbacks (ask AI), and the search row
  // should stay the default.
  const resultFollowsSearchRow = () =>
    defaultCommandResultIndex(filteredItems()) === 1;
  createEffect(
    on([query, categoryFilter], () => {
      listController.setSelectedIndex(resultFollowsSearchRow() ? 1 : 0);
    })
  );
  // Results fetched from the server (CRM contacts outside the cache, projects)
  // can appear after the query changes and reorder the rows: the default
  // selection follows them between the search row and the first result, until
  // the person picks a row themselves.
  createEffect(
    on(
      resultFollowsSearchRow,
      (hasResult) => {
        if (anchor.holding()) return;

        const selected = CommandState.selectedIndex();
        if (hasResult && selected === 0) listController.setSelectedIndex(1);
        if (!hasResult && selected === 1) listController.setSelectedIndex(0);
      },
      { defer: true }
    )
  );

  const selectedItem = () => {
    const items = filteredItems();
    const index = CommandState.selectedIndex();
    return items[index];
  };

  // Fire command highlight hooks (e.g. live theme preview) as the selection
  // moves via hover or arrow keys. The outgoing command's onHighlightEnd runs
  // before the incoming command's onHighlight; unmount (menu close) ends any
  // active highlight.
  let highlightedCommand: HotkeyCommand | undefined;
  const setHighlightedCommand = (command: HotkeyCommand | undefined) => {
    if (command === highlightedCommand) return;
    highlightedCommand?.onHighlightEnd?.();
    highlightedCommand = command;
    command?.onHighlight?.();
  };
  createEffect(() => {
    const item = selectedItem();
    setHighlightedCommand(item && isCommandItem(item) ? item.data : undefined);
  });
  onCleanup(() => setHighlightedCommand(undefined));

  const selectedIsCommand = () => {
    const item = selectedItem();
    return item && isCommandItem(item);
  };
  const selectedIsEntity = () => {
    const item = selectedItem();
    return item && (isEntityItem(item) || isUserItem(item));
  };
  /** Entities Cmd+K opens in a split, so they can open in a new tab too. */
  const selectedOpensInSplit = () => {
    const item = selectedItem();
    if (!item || !isEntityItem(item)) return false;
    if (isGithubPrEntity(item.data)) {
      return (
        USE_MACRO_PR_SUMMARY_BLOCK &&
        !(
          openGithubPullRequestsOnGithub() &&
          githubExternalUrl(item.data.metadata.url)
        )
      );
    }
    return item.data.type !== 'foreign';
  };
  const selectedIsSearch = () => {
    const item = selectedItem();
    return item && isSearchItem(item);
  };
  const selectedIsAskAi = () => {
    const item = selectedItem();
    return item && isAskAiItem(item);
  };

  const openResult = createCommandResultOpener();

  function handleItemAction(item: CommandMenuItem, openInNewSplit = false) {
    if (!item) return;
    props.onSelect?.(item);
    if (props.disableDefaultAction) {
      // Close like a normal selection, just without navigating/running.
      CommandState.close();
      CommandState.setQuery('');
      return;
    }
    analytics.track('command_menu_use', { itemType: item.bucket });

    if (isCommandItem(item)) {
      const command = item.data;
      trackCommandUsage(item.id);

      // Create opens its own launcher; other multi-stage commands stay here.
      if (
        command.activateCommandScopeId &&
        command.hotkeyToken !== TOKENS.global.createCommand
      ) {
        const commandScope = hotkeyScopeTree.get(
          command.activateCommandScopeId
        );
        if (commandScope) {
          commandScope.parentScopeId = hotkeyScope;
          setPressedKeys(new Set<string>());
          setActiveScope(commandScope.scopeId);
        }

        // Get commands from the nested scope
        const nestedCommands = getActiveCommandsFromScope(
          command.activateCommandScopeId,
          {
            sortByScopeLevel: false,
            hideShadowedCommands: false,
            hideCommandsWithoutHotkeys: false,
            limitToCurrentScope: true,
          }
        );
        CommandState.setQuery('');
        CommandState.setCommandScopeCommands(nestedCommands);
        CommandState.activateCommandScopePlaceholder(
          command.activateCommandScopeId
        );
        CommandState.setSelectedIndex(0);
        return;
      }

      // Regular command - close and run
      if (CommandState.commandScopeCommands().length > 0) {
        setActiveScope(hotkeyScope);
      }
      CommandState.close({ returnFocus: !destinationTakesKeyboard(item) });
      CommandState.setQuery('');
      runCommand(
        command,
        openInNewSplit && command.hotkeyToken?.startsWith('sidebar.goTo.')
          ? new KeyboardEvent('keydown', { shiftKey: true })
          : undefined
      );
      return;
    }

    if (item.kind === 'new-project') {
      CommandState.close();
      CommandState.setQuery('');
      popoverSplit({ type: 'component', id: 'project-compose' });
      return;
    }

    if (openResult(item, openInNewSplit)) {
      CommandState.close({ returnFocus: !destinationTakesKeyboard(item) });
      CommandState.setQuery('');
      return;
    }

    CommandState.close();
    CommandState.setQuery('');
  }

  const navDownHotkey = registerHotkey({
    hotkey: ['arrowdown', 'ctrl+j'],
    scopeId: hotkeyScope,
    description: () => t('commandMenu.moveSelectionDown'),
    keyDownHandler: () => {
      const items = filteredItems();
      if (items.length === 0) return false;
      if (
        CommandState.selectedIndex() >= items.length - 1 &&
        (pagination?.hasMore() || pagination?.isLoadingMore())
      ) {
        if (!pagination?.isLoadingMore())
          fireAndForget(pagination?.loadMore(), 'command-menu');
        return true;
      }
      const moved = listController.selectNext();
      anchor.hold();
      return moved;
    },
    runWithInputFocused: true,
    hide: true,
  });

  const navUpHotkey = registerHotkey({
    hotkey: ['arrowup', 'ctrl+k'],
    scopeId: hotkeyScope,
    description: () => t('commandMenu.moveSelectionUp'),
    keyDownHandler: () => {
      const items = filteredItems();
      if (items.length === 0) return false;
      const moved = listController.selectPrevious();
      anchor.hold();
      return moved;
    },
    runWithInputFocused: true,
    hide: true,
  });

  // The list trails the typed text by the query debounce. Enter brings it up
  // to date first, then acts at once: a deferred action would be lost if the
  // person kept typing.
  const actOnSelected = (act: (item: CommandMenuItem) => void) =>
    actOnCurrentSelection({ flushQuery, selectedItem, act });

  const confirmHotkey = registerHotkey({
    hotkey: 'enter',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.selectItem'),
    keyDownHandler: (event) => {
      if (event?.isComposing || event?.shiftKey) return false;
      return actOnSelected((item) => handleItemAction(item, false));
    },
    runWithInputFocused: true,
  });

  // Universal Input mounts its own menu and scope, so there Shift+Enter
  // stays a newline in its editor.
  const confirmSplitHotkey = registerHotkey({
    hotkey: 'shift+enter',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.openInNewSplit'),
    keyDownHandler: (event) => {
      if (event?.isComposing) return false;
      return actOnSelected((item) => handleItemAction(item, true));
    },
    runWithInputFocused: true,
  });

  const confirmTabHotkey = registerHotkey({
    hotkey: 'cmd+enter',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.openInNewTab'),
    condition: () => canOpenInNewTab() && selectedOpensInSplit(),
    keyDownHandler: (event) => {
      if (event?.isComposing) return false;
      return actOnSelected((item) =>
        openInNewTab(() => handleItemAction(item, false))
      );
    },
    runWithInputFocused: true,
  });

  const escapeHotkey = registerHotkey({
    hotkey: 'escape',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.closeCommandMenu'),
    keyDownHandler: () => {
      // If in command scope, go back to main menu
      if (CommandState.commandScopeCommands().length > 0) {
        CommandState.clearCommandScopeCommands();
        CommandState.setSelectedIndex(0);
        setActiveScope(hotkeyScope);
        return true;
      }
      // Entity action mode and normal mode both close the menu
      CommandState.dismiss();
      return true;
    },
    runWithInputFocused: true,
    hide: true,
  });

  // Backspace when query is empty goes back from command scope
  const backspaceHotkey = registerHotkey({
    hotkey: 'backspace',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.goBack'),
    keyDownHandler: () => {
      // Only handle if query is empty
      if (CommandState.query() !== '') {
        return false;
      }
      // If in command scope, go back
      if (CommandState.commandScopeCommands().length > 0) {
        CommandState.clearCommandScopeCommands();
        CommandState.setSelectedIndex(0);
        setActiveScope(hotkeyScope);
        return true;
      }
      // Entity action mode doesn't have "back" - just close with escape
      return false;
    },
    runWithInputFocused: true,
    hide: true,
  });

  const tabHotkey = registerHotkey({
    hotkey: 'tab',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.nextCategory'),
    keyDownHandler: () => {
      const currentIndex = categories().findIndex(
        (c) => c.id === categoryFilter()
      );
      const nextIndex = (currentIndex + 1) % categories().length;
      CommandState.setCategoryFilter(categories()[nextIndex].id);
      return true;
    },
    runWithInputFocused: true,
    hide: true,
  });

  registerHotkey({
    hotkey: 'shift+tab',
    scopeId: hotkeyScope,
    description: () => t('commandMenu.previousCategory'),
    keyDownHandler: () => {
      const currentIndex = categories().findIndex(
        (c) => c.id === categoryFilter()
      );
      const prevIndex =
        (currentIndex - 1 + categories().length) % categories().length;
      CommandState.setCategoryFilter(categories()[prevIndex].id);
      return true;
    },
    runWithInputFocused: true,
    hide: true,
  });

  onMount(() => {
    const element = commandMenuRef();
    if (element) {
      attachHotkeys(element);
    }
    // Returning from the composer mounts a new input in an already-open dialog.
    searchInput?.focus();
    if (CommandState.restoringDraft()) searchInput?.select();
  });

  const runHint = () => {
    const hint = CommandState.hint();
    if (!hint) return;
    props.onHint?.();
    CommandState.close();
    // After the dialog has gone, so its focus trap lets the hint move focus.
    setTimeout(hint.run);
  };
  // The hint's own key (e.g. ⌘P) works while the menu is open.
  onMount(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!CommandState.hint()?.matches(e)) return;
      e.preventDefault();
      e.stopPropagation();
      runHint();
    };
    document.addEventListener('keydown', onKeyDown);
    onCleanup(() => document.removeEventListener('keydown', onKeyDown));
  });

  const isInCommandScope = createMemo(
    () => CommandState.commandScopeCommands().length > 0
  );

  const isEntityActionMode = createMemo(() =>
    CommandState.isEntityActionMode()
  );

  // Back is only available in command scope (entity action mode just closes).
  const handleBack = () => {
    if (!isInCommandScope()) return;
    CommandState.clearCommandScopeCommands();
    CommandState.setSelectedIndex(0);
    // Match the Escape/Backspace handlers: restore the menu's hotkey scope.
    // Clicking the back button doesn't focus it in some browsers, so without
    // this the sub-view's command scope stays active and stray keypresses
    // (e.g. digits) would be routed to it.
    setActiveScope(hotkeyScope);
  };

  const categoryTabs = () =>
    categories().map((c) => ({
      value: c.id,
      label: c.label,
    }));

  return (
    <CommandMenuShell
      class={cn('max-h-[75vh]', props.class)}
      ref={setCommandMenuRef}
      depth={props.depth}
    >
      <CommandMenuShell.Header>
        <Show when={isInCommandScope()} fallback={<CommandMenuLogo />}>
          <button
            class="flex size-5 shrink-0 items-center justify-center text-ink-muted hover:text-ink transition-colors"
            onClick={handleBack}
            title={t('commandMenu.backWithEsc')}
          >
            <ArrowLeft class="size-3" />
          </button>
        </Show>
        <CommandMenuSearchInput
          ref={(element) => {
            searchInput = element;
          }}
          as="textarea"
          placeholder={
            CommandState.commandScopePlaceholder() ??
            (isEntityActionMode()
              ? t('commandMenu.searchActionsPlaceholder')
              : t('commandMenu.searchPlaceholder'))
          }
          value={CommandState.query()}
          onInput={trackInput}
          onCompositionEnd={(e) => props.onQueryInput(e.currentTarget, false)}
          // One line: Enter and Shift+Enter act on the rows, even when there
          // are none, and never add a line to the search.
          onBeforeInput={(e) => {
            if (
              e.inputType === 'insertLineBreak' ||
              e.inputType === 'insertParagraph'
            )
              e.preventDefault();
          }}
          onKeyDown={props.onQueryKeyDown}
          onKeyUp={(e) => props.onQueryKeyUp(e.currentTarget, e.isComposing)}
          autofocus
        />
      </CommandMenuShell.Header>

      <Show
        when={
          !isInCommandScope() && !isEntityActionMode() && CommandState.hint()
        }
      >
        {(hint) => (
          <button
            type="button"
            class="mx-2 mt-2 flex items-center justify-between gap-2 rounded-md border border-edge-muted bg-inset px-2.5 py-1.5 text-left text-ink-muted text-xs hover:bg-hover hover:text-ink"
            data-testid="command-menu-hint"
            onClick={runHint}
          >
            <span class="truncate">{hint().message}</span>
            <kbd class="shrink-0 rounded border border-edge-muted px-1 font-sans text-ink">
              {hint().shortcut}
            </kbd>
          </button>
        )}
      </Show>

      <Show when={isEntityActionMode() || !isInCommandScope()}>
        <CommandMenuShell.Toolbar
          class={cn(
            'pl-2.5 pr-1.5 pt-2 border-0 bg-transparent',
            isEntityActionMode() && 'gap-1.5'
          )}
        >
          <Show
            when={isEntityActionMode()}
            fallback={
              // The categories are radios: a click focuses the one clicked,
              // picked already or not, so a pointer's clicks hand focus back
              // to the field and typing goes on there. Arrow keys on a focused
              // category keep moving between categories.
              <div
                class="contents"
                onPointerDown={() => {
                  categoryPointer = true;
                }}
                onKeyDown={() => {
                  categoryPointer = false;
                }}
                onClick={() => {
                  if (categoryPointer) searchInput?.focus();
                }}
              >
                <Tabs
                  aria-label="Result categories"
                  size="sm"
                  options={categoryTabs()}
                  value={categoryFilter()}
                  onChange={CommandState.setCategoryFilter}
                />
              </div>
            }
          >
            <EntityActionPreview
              entities={CommandState.entityActionEntities()}
            />
          </Show>
        </CommandMenuShell.Toolbar>
      </Show>

      <CommandMenuShell.Body>
        <CommandResults
          items={filteredItems()}
          selectedIndex={CommandState.selectedIndex()}
          onSelect={handleItemAction}
          onItemMouseMove={selectFromPointer}
          scrollSelectedIntoView={listController.shouldScrollSelectedIntoView()}
          pagination={pagination}
          loading={isLoadingEntities()}
          searching={defaultCommandItems?.isSearchingEntities() ?? false}
        />
      </CommandMenuShell.Body>

      {/* Narrow windows leave out secondary hints, and a hint that still does
          not fit wraps onto a hidden second row instead of being cut off. */}
      <CommandMenuShell.Footer class="bg-transparent h-10 py-0 flex-wrap content-start gap-y-0">
        <span class="flex items-center gap-1 shrink-0 whitespace-nowrap h-full">
          <div class="flex gap-1">
            <div class="flex border border-edge-muted text-xxs rounded-md items-center px-1.5 py-px font-normal">
              <Hotkey shortcut={navUpHotkey.hotkey()} class="space-x-1" />
            </div>
            <div class="flex border border-edge-muted text-xxs rounded-md items-center px-1.5 py-px font-normal">
              <Hotkey shortcut={navDownHotkey.hotkey()} class="space-x-1" />
            </div>
          </div>
          {t('commandMenu.navigate')}
        </span>

        <Switch>
          <Match when={isInCommandScope()}>
            <HotkeyHint
              command={confirmHotkey}
              label={t('commandMenu.hintRunAction')}
            />
            <HotkeyHint
              command={backspaceHotkey}
              label={t('commandMenu.hintBack')}
              class="hidden sm:flex"
            />
          </Match>
          <Match when={selectedIsCommand() || isEntityActionMode()}>
            <HotkeyHint
              command={confirmHotkey}
              label={t('commandMenu.hintRunAction')}
            />
          </Match>
          <Match when={selectedIsSearch()}>
            <HotkeyHint
              command={confirmHotkey}
              label={t('commandMenu.hintSearch')}
            />
            <Show when={canOpenInNewSplit()}>
              <HotkeyHint
                command={confirmSplitHotkey}
                label={t('commandMenu.hintSearchInNewSplit')}
                class="hidden md:flex"
              />
            </Show>
          </Match>
          <Match when={selectedIsAskAi()}>
            <HotkeyHint
              command={confirmHotkey}
              label={t('commandMenu.hintAskAi')}
            />
          </Match>
          <Match when={selectedIsEntity()}>
            <HotkeyHint
              command={confirmHotkey}
              label={t('commandMenu.hintOpen')}
            />
            <Show when={canOpenInNewSplit()}>
              <HotkeyHint
                command={confirmSplitHotkey}
                label={t('commandMenu.openInNewSplit')}
                class="hidden md:flex"
              />
            </Show>
            <Show when={canOpenInNewTab() && selectedOpensInSplit()}>
              <HotkeyHint
                command={confirmTabHotkey}
                label={t('commandMenu.openInNewTab')}
                class="hidden md:flex"
              />
            </Show>
          </Match>
        </Switch>

        <Show when={!isInCommandScope() && !isEntityActionMode()}>
          <HotkeyHint
            command={tabHotkey}
            label={t('commandMenu.hintCategory')}
            class="hidden sm:flex"
          />
        </Show>
        <Show
          when={isInCommandScope()}
          fallback={
            <HotkeyHint
              command={escapeHotkey}
              label={t('commandMenu.hintClose')}
            />
          }
        >
          <HotkeyHint
            command={escapeHotkey}
            label={t('commandMenu.hintBack')}
          />
        </Show>
      </CommandMenuShell.Footer>
    </CommandMenuShell>
  );
}

/** Preview row showing entities being acted upon in entity action mode */
function EntityActionPreview(props: { entities: EntityData[] }) {
  const displayEntities = () => props.entities.slice(0, 2);
  const remainingCount = () => Math.max(0, props.entities.length - 2);

  return (
    <>
      <For each={displayEntities()}>
        {(entity) => <EntitySelectionBadge entity={entity} />}
      </For>
      <Show when={remainingCount() > 0}>
        <Badge size="sm">
          {t('commandMenu.moreCount', { count: remainingCount() })}
        </Badge>
      </Show>
    </>
  );
}

function HotkeyHint(props: {
  command: RegisterHotkeyReturn;
  label: string;
  class?: string;
}) {
  return (
    <CommandMenuHotkeyHint
      hotkey={<Hotkey shortcut={props.command.hotkey()} class="space-x-1" />}
      label={props.label}
      class={props.class}
    />
  );
}
