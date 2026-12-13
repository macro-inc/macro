import {
  DO_REPLACE_COMMAND,
  DO_REPLACE_ONCE_COMMAND,
  DO_SEARCH_COMMAND,
} from '@core/component/LexicalMarkdown/plugins';
import { REVEAL_NODE_COMMAND } from '@core/component/LexicalMarkdown/plugins/heading-folds';
import { revealToggleForFind } from '@core/component/LexicalMarkdown/plugins/toggle/revealToggleForFind';
import { OfficeFindReplaceBar } from '@core/component/OfficeFindReplaceBar';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import { createCallback } from '@solid-primitives/rootless';
import { createEffect, createSignal, on, onCleanup, Show } from 'solid-js';
import { useMarkdownDocument } from '../context/markdown-document-context';

export function FindAndReplace(props: { hotkeyScope?: string } = {}) {
  const { permissions, state } = useMarkdownDocument();
  const canEdit = permissions.canEdit;
  const {
    md: mdData,
    findAndReplace: findAndReplaceStore,
    setFindAndReplace: setFindAndReplaceStore,
  } = state.editor;
  const editor = () => mdData.editor;
  const scopeId = () => props.hotkeyScope;

  let inputRef: HTMLInputElement | undefined;
  let performSearchTimeout: ReturnType<typeof setTimeout> | undefined;
  const [focusTrigger, setFocusTrigger] = createSignal(0);

  onCleanup(() => clearTimeout(performSearchTimeout));
  let clearRevealedMatch: (() => void) | undefined;
  const clearLocalReveal = () => {
    clearRevealedMatch?.();
    clearRevealedMatch = undefined;
  };
  createEffect(
    on(
      [editor, canEdit, () => findAndReplaceStore.searchIsOpen],
      clearLocalReveal
    )
  );
  onCleanup(clearLocalReveal);

  const closeSearch = () => {
    clearTimeout(performSearchTimeout);
    setFindAndReplaceStore('searchIsOpen', false);
    setFindAndReplaceStore('isSearching', false);
    setFindAndReplaceStore('searchInputText', '');
    setFindAndReplaceStore('replaceInputOpen', false);
    setFindAndReplaceStore('replaceInputText', '');
    setFindAndReplaceStore('listOffset', []);
    setFindAndReplaceStore('styles', []);
    setFindAndReplaceStore('currentMatch', -1);
    setFindAndReplaceStore('currentQuery', '');
  };

  const toggleReplaceInput = () => {
    setFindAndReplaceStore(
      'replaceInputOpen',
      !findAndReplaceStore.replaceInputOpen
    );
  };

  const getMatchDocumentElement = (
    matchIndex: number,
    revealToggle = false
  ) => {
    const editorInstance = editor();
    if (!editorInstance) return;

    const offset = findAndReplaceStore.listOffset.find(
      (item) => item.pairKey === matchIndex + 1
    );
    if (!offset) return;

    // A match inside a folded section unfolds it before we scroll to it.
    editorInstance.dispatchCommand(REVEAL_NODE_COMMAND, offset.key);
    if (revealToggle) {
      clearLocalReveal();
      clearRevealedMatch = revealToggleForFind(
        editorInstance,
        offset.key,
        canEdit()
      );
    }
    const element = editorInstance.getElementByKey(offset.key);
    return element?.parentElement ?? element ?? undefined;
  };

  const scrollToCurrentHighlight = (matchIndex: number) => {
    const matchElement = getMatchDocumentElement(matchIndex, true);
    if (!matchElement) return;

    matchElement.scrollIntoView({
      behavior: 'smooth',
      block: 'center',
      inline: 'nearest',
    });
  };

  const [scrollToNext, setScrollToNext] = createSignal<boolean>(false);

  createEffect(
    on(scrollToNext, () => {
      const currentMatch: number = findAndReplaceStore.currentMatch;
      if (
        scrollToNext() &&
        currentMatch === -1 &&
        findAndReplaceStore.listOffset.length > 0
      ) {
        let highlightToScrollTo: number = 0;
        const scrollContainer = mdData.scrollContainer;
        if (scrollContainer) {
          const scrollRect = scrollContainer.getBoundingClientRect();
          const seenMatchIndexes = new Set<number>();
          for (const offset of findAndReplaceStore.listOffset) {
            const matchIndex = (offset.pairKey ?? 1) - 1;
            if (seenMatchIndexes.has(matchIndex)) continue;
            seenMatchIndexes.add(matchIndex);

            const element = getMatchDocumentElement(matchIndex);
            if (!element) continue;

            const rect = element.getBoundingClientRect();
            if (rect.top >= scrollRect.top - 100) {
              highlightToScrollTo = matchIndex;
              break;
            }
          }
        }
        setFindAndReplaceStore('currentMatch', highlightToScrollTo);
        scrollToCurrentHighlight(highlightToScrollTo);
        setScrollToNext(false);
      }
    })
  );

  const jumpTo = createCallback((dir: 'next' | 'prev', replace = false) => {
    const currentMatch: number = findAndReplaceStore.currentMatch;
    const matches = findAndReplaceStore.matches;
    if (matches === 0) return;

    let highlightToScrollTo: number = findAndReplaceStore.currentMatch;
    if (currentMatch === -1) {
      setScrollToNext(true);
      return;
    } else {
      if (dir === 'prev') {
        highlightToScrollTo =
          currentMatch <= 0 ? matches - 1 : currentMatch - 1;
        setFindAndReplaceStore('currentMatch', highlightToScrollTo);
      } else {
        if (!replace) {
          highlightToScrollTo =
            currentMatch >= matches - 1 ? 0 : currentMatch + 1;
          setFindAndReplaceStore('currentMatch', highlightToScrollTo);
        } else {
          setFindAndReplaceStore(
            'currentMatch',
            currentMatch >= matches - 1 ? 0 : highlightToScrollTo
          );
          highlightToScrollTo = (highlightToScrollTo + 1) % matches;
        }
      }
    }
    scrollToCurrentHighlight(highlightToScrollTo);
  });

  const _performSearch = createCallback((jump: boolean) => {
    const query: string = findAndReplaceStore.searchInputText;
    if (!query) {
      setFindAndReplaceStore('listOffset', []);
      setFindAndReplaceStore('styles', []);
      setFindAndReplaceStore('currentQuery', '');
      setFindAndReplaceStore('currentMatch', -1);
      setFindAndReplaceStore('isSearching', false);
      return;
    }
    editor()?.dispatchCommand(DO_SEARCH_COMMAND, query);

    if (jump) {
      jumpTo('next');
    }
    setFindAndReplaceStore('currentQuery', query);
    setFindAndReplaceStore('isSearching', false);
  });

  const performSearch = (newQuery: boolean, debounced = true, jump = false) => {
    if (newQuery) {
      clearLocalReveal();
      setFindAndReplaceStore('currentQuery', '');
      setFindAndReplaceStore('currentMatch', -1);
      setFindAndReplaceStore(
        'isSearching',
        !!findAndReplaceStore.searchInputText
      );
      setFindAndReplaceStore('listOffset', []);
      setFindAndReplaceStore('styles', []);
    }
    clearTimeout(performSearchTimeout);
    performSearchTimeout = setTimeout(
      () => {
        if (findAndReplaceStore.searchInputText) _performSearch(jump);
      },
      debounced ? 325 : 0
    );
  };

  const stepOrSearch = (dir: 'next' | 'prev') => {
    const query = findAndReplaceStore.searchInputText;
    if (!query) return;
    if (
      findAndReplaceStore.matches > 0 &&
      findAndReplaceStore.currentQuery === query
    ) {
      jumpTo(dir);
    } else {
      performSearch(true, false, true);
    }
  };

  const replaceTextAtIndex = createCallback(() => {
    if (!canEdit()) return;
    const replaceString = findAndReplaceStore.replaceInputText;
    if (!replaceString || findAndReplaceStore.matches === 0) return;
    if (replaceString === findAndReplaceStore.searchInputText) return;

    if (findAndReplaceStore.currentMatch === -1) {
      jumpTo('next');
      return;
    }

    scrollToCurrentHighlight(
      (findAndReplaceStore.currentMatch + 1) % findAndReplaceStore.matches
    );
    editor()?.dispatchCommand(DO_REPLACE_ONCE_COMMAND, {
      replaceString,
      nodeKeyOffsetList: findAndReplaceStore.listOffset.filter(
        (offset) => offset.pairKey === findAndReplaceStore.currentMatch + 1
      ),
    });
  });

  const replaceTextAll = createCallback(() => {
    if (!canEdit()) return;
    const replaceString = findAndReplaceStore.replaceInputText;
    if (!replaceString || findAndReplaceStore.matches === 0) return;
    editor()?.dispatchCommand(DO_REPLACE_COMMAND, {
      replaceString,
      nodeKeyOffsetList: findAndReplaceStore.listOffset,
    });
  });

  const handleFindShortcut = () => {
    if (findAndReplaceStore.searchIsOpen) {
      if (inputRef === document.activeElement) {
        closeSearch();
      } else {
        setFocusTrigger((n) => n + 1);
      }
    } else {
      setFindAndReplaceStore('searchIsOpen', true);
    }
  };

  createEffect(() => {
    const currentScopeId = scopeId();
    if (!currentScopeId) return;

    const registration = registerHotkey({
      hotkey: 'cmd+f',
      scopeId: currentScopeId,
      hotkeyToken: TOKENS.md.find,
      description: 'Find in Document',
      runWithInputFocused: true,
      keyDownHandler: () => {
        handleFindShortcut();
        return true;
      },
    });

    onCleanup(() => registration.dispose());
  });

  const status = () => {
    if (findAndReplaceStore.isSearching) return 'Searching…';
    if (!findAndReplaceStore.searchInputText) return '';
    if (findAndReplaceStore.matches > 0) {
      const current =
        findAndReplaceStore.currentMatch === -1
          ? '–'
          : findAndReplaceStore.currentMatch + 1;
      return `${current} of ${findAndReplaceStore.matches}`;
    }
    return 'No results';
  };

  const canReplaceOne = () =>
    findAndReplaceStore.matches > 0 &&
    !!findAndReplaceStore.replaceInputText &&
    findAndReplaceStore.replaceInputText !==
      findAndReplaceStore.searchInputText;

  return (
    <Show when={findAndReplaceStore.searchIsOpen}>
      <OfficeFindReplaceBar
        query={findAndReplaceStore.searchInputText}
        onQueryChange={(value) => {
          setFindAndReplaceStore('searchInputText', value);
          performSearch(true, true);
        }}
        replacement={findAndReplaceStore.replaceInputText}
        onReplacementChange={(value) =>
          setFindAndReplaceStore('replaceInputText', value)
        }
        status={status()}
        searching={findAndReplaceStore.isSearching}
        canNavigate={findAndReplaceStore.matches > 0}
        onPrev={() => stepOrSearch('prev')}
        onNext={() => stepOrSearch('next')}
        onClose={closeSearch}
        canEdit={canEdit()}
        replacing={findAndReplaceStore.replaceInputOpen}
        onToggleReplace={toggleReplaceInput}
        canReplace={canReplaceOne()}
        canReplaceAll={
          findAndReplaceStore.matches > 0 &&
          !!findAndReplaceStore.replaceInputText
        }
        onReplace={replaceTextAtIndex}
        onReplaceAll={replaceTextAll}
        findInputRef={(el) => {
          inputRef = el;
        }}
        focusTrigger={focusTrigger()}
        onFindShortcut={handleFindShortcut}
        ariaLabel="Find and replace"
        findPlaceholder="Find…"
        replacePlaceholder="Replace with…"
        replaceAllButtonLabel="All"
      />
    </Show>
  );
}
