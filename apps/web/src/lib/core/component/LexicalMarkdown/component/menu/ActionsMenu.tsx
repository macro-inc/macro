import { t } from '@app/lib/i18n';
import { type PortalScope, ScopedPortal } from '@core/component/ScopedPortal';
import clickOutside from '@core/directive/clickOutside';
import { useIsKeyPressActive } from '@core/util/useIsKeyPressActive';
import { cn, Surface } from '@ui';
import { getNormalizedKeyString } from '@ui/components/Hotkey';
import type { LexicalEditor } from 'lexical';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  onCleanup,
  onMount,
  Show,
  untrack,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { floatWithElement } from '../../directive/floatWithElement';
import { floatWithSelection } from '../../directive/floatWithSelection';
import {
  autoRegister,
  CLOSE_ACTION_SEARCH_COMMAND,
  REMOVE_ACTION_SEARCH_COMMAND,
} from '../../plugins';
import { ACTIONS } from '../../plugins/actions/actions';
import { availableActions } from '../../plugins/actions/available-actions';
import {
  slashMenuList,
  sortBySection,
} from '../../plugins/actions/slash-menu-list';
import {
  type Action,
  ActionCategory,
  type ActionContext,
} from '../../plugins/actions/types';
import { hasPromptBlocks } from '../../plugins/code/prompt-blocks';
import type { MenuOperations } from '../../shared/inlineMenu';
import { pointerMoved } from './pointerMoved';
import { useMenuKeyboardNavigation } from './useMenuKeyboardNavigation';

false && clickOutside;
false && floatWithSelection;
false && floatWithElement;

// Surface's p-px border (2px) + py-2 padding (16px)
const PANEL_DECORATION_HEIGHT = 18;
// About 12 rows with their section labels.
const MAX_MENU_HEIGHT = 420;
// Less room than this below the caret opens the menu above it.
const MIN_ROOM_BELOW = 200;

function sectionLabel(category: ActionCategory) {
  return match(category)
    .with(ActionCategory.TEXT, () => t('slashMenu.sectionText'))
    .with(ActionCategory.LISTS, () => t('slashMenu.sectionLists'))
    .with(ActionCategory.MEDIA, () => t('slashMenu.sectionMedia'))
    .with(ActionCategory.MACRO, () => t('slashMenu.sectionMacro'))
    .with(ActionCategory.DATA, () => t('slashMenu.sectionData'))
    .exhaustive();
}

function ActionsMenuItem(props: {
  action: Action;
  index: number;
  selected: boolean;
  editor: LexicalEditor;
  actionContext?: ActionContext;
  /** Name the row's section in place of its trigger and keys (filtering). */
  showSection: boolean;
  setIndex: (index: number) => void;
  setOpen: (open: boolean) => void;
}) {
  const hotkey = () =>
    props.action.hotkey
      ? getNormalizedKeyString({ token: props.action.hotkey })
      : '';
  let itemRef: HTMLDivElement | undefined;

  createEffect(() => {
    if (props.selected && itemRef) {
      itemRef.scrollIntoView({ block: 'nearest' });
    }
  });

  return (
    <div
      ref={itemRef}
      on:mouseup={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      on:pointerdown={(e) => {
        // Keep the editor focused so /gif (and other slash actions) can run.
        // iOS still emits mousedown after a cancelled pointerdown; cancel both.
        e.preventDefault();
      }}
      on:mousedown={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      on:click={(e) => {
        e.preventDefault();
        e.stopPropagation();
        props.editor.dispatchCommand(REMOVE_ACTION_SEARCH_COMMAND, undefined);
        const { action, dependencies } = props.action;
        if (action) {
          if (dependencies !== undefined) {
            if (props.editor.hasNodes(dependencies)) {
              action(props.editor, props.actionContext);
            } else {
              console.error(
                'Dispatched Action with missing dependencies:',
                props.action
              );
            }
          } else {
            action(props.editor, props.actionContext);
          }
        }
        props.setOpen(false);
      }}
      on:mousemove={(e) => {
        if (pointerMoved(e)) props.setIndex(props.index);
      }}
      role="option"
      aria-selected={props.selected}
      class={cn('group flex items-center p-1.5 mx-1.5 rounded-md', {
        'bg-ink/5': props.selected,
      })}
    >
      <div class="flex flex-row gap-2 items-center w-full">
        <div class="size-4 flex items-center justify-center text-ink-extra-muted">
          <Dynamic component={props.action.icon} class="size-4" />
        </div>
        <p class="text-sm text-ink font-medium flex-1 grow truncate">
          {props.action.name}
        </p>
        <div class="flex shrink-0 items-center gap-2.5 text-[11.5px] text-ink-extra-muted">
          <Show
            when={!props.showSection}
            fallback={<span>{sectionLabel(props.action.category)}</span>}
          >
            <Show when={props.action.shortcut}>
              {(shortcut) => <span class="font-mono">{shortcut()}</span>}
            </Show>
            <Show when={hotkey()}>{(keys) => <span>{keys()}</span>}</Show>
          </Show>
        </div>
      </div>
    </div>
  );
}

export function ActionMenu(props: {
  editor: LexicalEditor;
  menu: MenuOperations;
  anchor?: HTMLElement | null;
  portalScope?: PortalScope;
  /** whether the menu checks against block boundary in floating middleware. uses floating-ui default if false. */
  useBlockBoundary?: boolean;
  /** Extra actions appended to the default action list. */
  additionalActions?: Action[];
  /** IDs of default actions to exclude from the menu. */
  ignoreActionIds?: string[];
  actionContext?: ActionContext;
}) {
  const { isOpen, setIsOpen } = props.menu;

  let menuRef!: HTMLDivElement;

  const [mountSelection, setMountSelection] = createSignal<Selection | null>();

  const [menuAvailableHeight, setMenuAvailableHeight] = createSignal<
    number | undefined
  >(undefined);

  // The smaller of the cap and the room on the side the menu opened, less
  // the Surface decorations.
  const contentMaxHeight = () => {
    const h = Math.min(MAX_MENU_HEIGHT, menuAvailableHeight() ?? Infinity);
    return Math.max(0, h - PANEL_DECORATION_HEIGHT);
  };

  // Filtering a few dozen commands is cheap, so the list follows every key:
  // Enter always runs a row of the query on screen.
  const searchTerm = () => props.menu.searchTerm().toLowerCase();

  const [, setEditorParent] = createSignal<HTMLElement>();
  autoRegister(() =>
    props.editor.registerRootListener(() => {
      setEditorParent(
        props.editor.getRootElement()?.parentElement ?? undefined
      );
    })
  );

  const merged: Action[] = [...ACTIONS];
  for (const override of props.additionalActions ?? []) {
    const idx = merged.findIndex((a) => a.id === override.id);
    if (idx >= 0) merged[idx] = override;
    else merged.push(override);
  }
  const validActions = () =>
    availableActions(sortBySection(merged), {
      databasesEnabled: true,
      promptBlocksEnabled: hasPromptBlocks(props.editor),
      ignoreActionIds: props.ignoreActionIds,
      hasNodes: (dependencies) => props.editor.hasNodes(dependencies),
    });

  const menuList = createMemo(() =>
    slashMenuList(validActions(), searchTerm())
  );
  const filteredItems = () => menuList().items;

  // The row the arrow keys or pointer picked, for the query it was picked
  // under. A new query starts again at its first row; no rows select nothing.
  const [pick, setPick] = createSignal({ term: '', index: 0 });
  const selectedIndex = () => {
    const count = filteredItems().length;
    if (count === 0) return -1;
    const { term, index } = pick();
    return term === searchTerm() ? Math.min(index, count - 1) : 0;
  };
  const setSelectedIndex = (index: number) =>
    setPick({ term: searchTerm(), index });

  const { isKeypressActive } = useIsKeyPressActive();
  const setSelectedIndexFromMouse = (index: number) => {
    if (isKeypressActive()) return;
    setSelectedIndex(index);
  };
  const filtering = () =>
    menuList().groups.some((group) => group.heading.kind === 'results');

  const [escapeSpaceState, setEscapeSpaceState] = createSignal<
    'start' | 'single' | null
  >('start');
  createEffect(() => {
    if (!isOpen()) {
      setEscapeSpaceState('start');
    }
  });

  createEffect(() => {
    if (props.anchor) return;
    if (isOpen()) {
      setMountSelection(document.getSelection());
      setSelectedIndex(0);
    } else {
      setMountSelection(null);
    }
  });

  const closeMenu = () => {
    props.editor.dispatchCommand(CLOSE_ACTION_SEARCH_COMMAND, undefined);
    setIsOpen(false);
  };

  const selectCurrentItem = () => {
    const selectedItem = filteredItems()[selectedIndex()];
    // With no results, Enter does nothing; a space closes the menu.
    if (!selectedItem) return;
    props.editor.dispatchCommand(REMOVE_ACTION_SEARCH_COMMAND, undefined);
    selectedItem.action(props.editor, props.actionContext);
    setIsOpen(false);
  };

  useMenuKeyboardNavigation({
    isActive: isOpen,
    onUp: () => {
      const count = filteredItems().length;
      if (count === 0) return;
      setSelectedIndex((selectedIndex() - 1 + count) % count);
    },
    onDown: () => {
      const count = filteredItems().length;
      if (count === 0) return;
      setSelectedIndex((selectedIndex() + 1) % count);
    },
    onLeft: () => {},
    onRight: () => {},
    onSelect: selectCurrentItem,
    onClose: closeMenu,
    onSpace: () => {
      switch (escapeSpaceState()) {
        case 'single':
        case 'start':
          closeMenu();
          return true;
        case null:
          setEscapeSpaceState('single');
          return false;
      }
      return false;
    },
    onOtherKey: () => {
      setEscapeSpaceState(null);
    },
  });

  onMount(() => {
    const focusOut = () => {
      // A newly inserted decorator can focus a control during reconciliation.
      // Dispatch after that commit so closing the menu gets a writable state.
      queueMicrotask(() => {
        if (isOpen()) closeMenu();
      });
    };
    document.addEventListener('focusout', focusOut);
    onCleanup(() => {
      document.removeEventListener('focusout', focusOut);
    });
  });

  const inner = createMemo(() => {
    return (
      <Show
        when={filteredItems().length > 0}
        fallback={
          <div class="px-3 py-1.5 text-sm text-ink-muted">
            {t('slashMenu.noResults')}
          </div>
        }
      >
        <For each={menuList().groups}>
          {(group) => {
            const label = () =>
              group.heading.kind === 'section'
                ? sectionLabel(group.heading.category)
                : t('slashMenu.results');
            return (
              <div role="group" aria-label={label()}>
                <div
                  aria-hidden="true"
                  class="px-3 pt-2 pb-0.5 text-[11px] leading-[13px] text-ink-muted"
                >
                  {label()}
                </div>
                <For each={group.entries}>
                  {(entry) => (
                    <ActionsMenuItem
                      action={entry.action}
                      index={entry.index}
                      selected={entry.index === selectedIndex()}
                      editor={props.editor}
                      actionContext={props.actionContext}
                      showSection={filtering()}
                      setIndex={setSelectedIndexFromMouse}
                      setOpen={setIsOpen}
                    />
                  )}
                </For>
              </div>
            );
          }}
        </For>
      </Show>
    );
  });

  const clickOutsideHandler = () => {
    closeMenu();
  };

  const floatWithElementProps = () =>
    props.anchor
      ? {
          element: () => props.anchor,
          useBlockBoundary: props.useBlockBoundary,
        }
      : undefined;

  const floatWithSelectionProps = () =>
    !props.anchor
      ? {
          selection: untrack(mountSelection),
          reactiveOnContainer: props.editor.getRootElement(),
          useBlockBoundary: props.useBlockBoundary,
          onAvailableHeight: setMenuAvailableHeight,
          fullHeight: MAX_MENU_HEIGHT,
          minRoomBelow: MIN_ROOM_BELOW,
        }
      : undefined;

  return (
    <Show when={isOpen()}>
      <ScopedPortal scope={props.portalScope}>
        <div
          data-holds-prompts
          class="min-w-[min(20rem,calc(100cqw-1rem-2px))] max-w-[min(24rem,calc(100cqw-1rem-2px))] mobile:w-[calc(100cqw-1rem-2px)] cursor-default select-none z-modal-content menu-open-animation"
          use:floatWithElement={floatWithElementProps()}
          use:floatWithSelection={floatWithSelectionProps()}
          use:clickOutside={clickOutsideHandler}
          on:touchstart={(e) => e.stopPropagation()}
          ref={menuRef}
        >
          <Surface depth={2} hideBorder class="menu-surface rounded-xl py-1.5">
            <div
              role="listbox"
              aria-label={t('slashMenu.label')}
              class="overflow-y-auto [scrollbar-color:var(--color-edge)_transparent] [scrollbar-width:thin]"
              style={{ 'max-height': `${contentMaxHeight()}px` }}
            >
              {inner()}
            </div>
          </Surface>
        </div>
      </ScopedPortal>
    </Show>
  );
}
