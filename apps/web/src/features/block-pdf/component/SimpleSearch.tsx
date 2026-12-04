import {
  createFindBarFocus,
  type FindBarController,
  type FindBarField,
} from '@core/component/createFindBarController';
import { FindBar } from '@core/component/FindBar';
import { IS_MAC } from '@core/constant/isMac';
import { createEffect, createSignal, onCleanup, Show, untrack } from 'solid-js';
import { usePdfViewer } from '../context/pdf-viewer-context';
import {
  useJumpToResult,
  useSearchClose,
  useSearchResults,
  useSearchStart,
} from '../signal/search';

export function SimpleSearch() {
  const pdfViewer = usePdfViewer();
  const rootElement = pdfViewer.rootElement;
  const searchStart = useSearchStart();
  const searchResults = useSearchResults();
  const jumpToResult = useJumpToResult();
  const closeSearchBar = useSearchClose();
  const locationPending = pdfViewer.searchNavigationPending;
  const [inputEl, setInputEl] = createSignal<FindBarField>();
  const [isOpen, setIsOpen] = createSignal(false);
  const [searchText, setSearchText] = createSignal('');
  const [isPending, setIsPending] = createSignal(false);
  const focus = createFindBarFocus({
    isOpen,
    inputEl,
    fallbackFocus: () =>
      rootElement()
        ?.querySelector<HTMLElement>('.pdfViewerContainer')
        ?.focus({ preventScroll: true }),
  });

  createEffect(() => {
    if (untrack(locationPending)) return;
    const text = untrack(searchText);
    if (isOpen()) {
      searchStart({ query: text });
      if (text) setIsPending(true);
    }
  });

  // Sync the input value when the search subsystem normalizes/echoes a query.
  // Clear the pending flag once the results match the current query — guards
  // against the controller emitting a stale matchesCount mid-transition.
  createEffect(() => {
    const r = searchResults();
    if (untrack(locationPending)) return;
    if (r?.query != null) setSearchText(r.query);
    if (r?.query === untrack(searchText)) setIsPending(false);
  });

  const submittedQuery = () => searchResults()?.query ?? '';
  const total = () => searchResults()?.count.total ?? 0;
  const current = () => searchResults()?.count.current ?? 0;

  const submit = () => {
    const query = searchText();
    searchStart({ query });
    if (query) setIsPending(true);
  };

  const next = () => {
    const result = searchResults();
    if (!result || result.count.total === 0) return;
    const { matches, count } = result;
    const idx = count.current === count.total ? 0 : count.current;
    jumpToResult(matches[idx]);
  };

  const previous = () => {
    const result = searchResults();
    if (!result || result.count.total === 0) return;
    const { matches, count } = result;
    const idx = count.current === 1 ? count.total - 1 : count.current - 2;
    jumpToResult(matches[idx]);
  };

  const open = () => {
    focus.remember();
    setIsOpen(true);
  };

  const close = () => {
    closeSearchBar();
    setIsOpen(false);
    focus.giveBack();
  };

  const controller: FindBarController = {
    isOpen,
    query: searchText,
    setQuery: setSearchText,
    submittedQuery,
    activeIndex: current,
    hasUnsubmittedChanges: () => searchText() !== submittedQuery(),
    isPending,
    resultsCount: total,
    canNext: () => total() > 0,
    canPrevious: () => total() > 0,
    open,
    close,
    submit,
    next,
    previous,
    setInputEl: (el) => setInputEl(el),
  };

  const handleHotkey = (e: KeyboardEvent) => {
    if (!((IS_MAC ? e.metaKey : e.ctrlKey) && e.key === 'f')) return;
    e.stopPropagation();
    e.preventDefault();
    const input = inputEl();
    if (isOpen()) {
      if (input?.contains(document.activeElement)) {
        close();
      } else {
        input?.focus();
        input?.select();
      }
    } else {
      open();
      input?.focus();
    }
  };

  createEffect(() => {
    const element = rootElement();
    if (!element) return;
    element.addEventListener('keydown', handleHotkey);
    onCleanup(() => {
      element.removeEventListener('keydown', handleHotkey);
    });
  });

  return (
    <Show when={isOpen()}>
      <FindBar
        class="absolute top-4 right-4 z-simple-search max-w-[calc(100%-2rem)] touch:top-[calc(var(--mobile-content-inset-top,0)+0.5rem)] touch:right-3 touch:w-80 touch:max-w-[calc(100%-1.5rem)]"
        controller={controller}
      />
    </Show>
  );
}
