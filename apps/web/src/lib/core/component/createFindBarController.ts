import { type Accessor, createEffect, createSignal, on } from 'solid-js';

type FindBarSourceContext = {
  isOpen: Accessor<boolean>;
  submittedQuery: Accessor<string>;
  activeIndex: Accessor<number>;
};

type FindBarSource<T> = {
  results: Accessor<T[]>;
  isFetching: Accessor<boolean>;
  navigate: (result: T) => void;
  validateText?: (text: string) => boolean;
  totalCount?: Accessor<number | undefined>;
  /** When false, `previous()` stops at index 1. Defaults to true. */
  wrapPrevious?: Accessor<boolean>;
  /** When false, `next()` stops at the last result. Defaults to true. */
  wrapNext?: Accessor<boolean>;
};

/** The find bar, whose own controls are never where the focus returns to. */
const FIND_BAR_SELECTOR = '[data-find-bar]';

type FocusOrigin = { element: HTMLElement; range?: Range };

/** The find bar's text field: an input, or an editor that acts as one. */
export type FindBarField = Pick<
  HTMLInputElement,
  'focus' | 'select' | 'contains'
>;

export type FindBarController = {
  isOpen: Accessor<boolean>;
  query: Accessor<string>;
  setQuery: (value: string) => void;
  submittedQuery: Accessor<string>;
  activeIndex: Accessor<number>;
  hasUnsubmittedChanges: Accessor<boolean>;
  isPending: Accessor<boolean>;
  resultsCount: Accessor<number>;
  canNext: Accessor<boolean>;
  canPrevious: Accessor<boolean>;
  open: () => void;
  close: () => void;
  submit: () => void;
  next: () => void;
  previous: () => void;
  setInputEl: (el: FindBarField | undefined) => void;
};

type FindBarControllerOptions = {
  /**
   * Fires synchronously inside `submit()` *before* `submittedQuery` updates.
   * Lets callers run side-effects (e.g. clearing an existing selection)
   * that must complete before downstream results-driven effects run.
   */
  onBeforeSubmit?: () => void;
  /**
   * Takes focus when the bar closes and the element focused before it opened
   * is gone, as a menu item the bar was opened from is.
   */
  fallbackFocus?: () => void;
};

export function createFindBarController<T>(
  makeSource: (ctx: FindBarSourceContext) => FindBarSource<T>,
  options: FindBarControllerOptions = {}
): FindBarController {
  const [isOpen, setIsOpen] = createSignal(false);
  const [query, setQuery] = createSignal('');
  const [submittedQuery, setSubmittedQuery] = createSignal('');
  const [activeIndex, setActiveIndex] = createSignal(0);
  const [inputEl, setInputEl] = createSignal<FindBarField>();

  // The bar unmounts with the focus in it, so closing gives the focus back to
  // where it was before the bar opened, with an editor's caret where it was:
  // focusing an editor alone puts the caret at its start.
  let focusBeforeOpen: FocusOrigin | undefined;
  const focusOutsideBar = (): FocusOrigin | undefined => {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || active === document.body) return;
    if (active.closest(FIND_BAR_SELECTOR)) return;
    const selection = document.getSelection();
    const range =
      active.isContentEditable && selection?.rangeCount
        ? selection.getRangeAt(0).cloneRange()
        : undefined;
    return range && active.contains(range.startContainer)
      ? { element: active, range }
      : { element: active };
  };
  const returnFocus = () => {
    const origin = focusBeforeOpen;
    focusBeforeOpen = undefined;
    if (origin?.element.isConnected) {
      origin.element.focus({ preventScroll: true });
      const { range } = origin;
      if (
        range &&
        document.activeElement === origin.element &&
        origin.element.contains(range.startContainer)
      ) {
        document.getSelection()?.removeAllRanges();
        document.getSelection()?.addRange(range);
      }
    }
    if (!origin || document.activeElement !== origin.element) {
      options.fallbackFocus?.();
    }
  };

  const source = makeSource({ isOpen, submittedQuery, activeIndex });
  const validateText = source.validateText ?? ((text) => text.length > 0);

  createEffect(
    on(source.results, (rs) => {
      if (!isOpen()) return;
      if (rs.length === 0) {
        setActiveIndex(0);
        return;
      }
      const current = activeIndex();
      const nextIdx =
        current === 0 ? 1 : Math.max(1, Math.min(current, rs.length));
      setActiveIndex(nextIdx);
      source.navigate(rs[nextIdx - 1]);
    })
  );

  const wrapNext = () => source.wrapNext?.() ?? true;
  const wrapPrevious = () => source.wrapPrevious?.() ?? true;

  const next = () => {
    const rs = source.results();
    if (rs.length === 0) return;
    if (activeIndex() >= rs.length && !wrapNext()) return;
    const i = activeIndex() >= rs.length ? 1 : activeIndex() + 1;
    setActiveIndex(i);
    source.navigate(rs[i - 1]);
  };

  const previous = () => {
    const rs = source.results();
    if (rs.length === 0) return;
    if (activeIndex() <= 1 && !wrapPrevious()) return;
    const i = activeIndex() <= 1 ? rs.length : activeIndex() - 1;
    setActiveIndex(i);
    source.navigate(rs[i - 1]);
  };

  const submit = () => {
    const trimmed = query().trim();
    options.onBeforeSubmit?.();
    setSubmittedQuery(validateText(trimmed) ? trimmed : '');
  };

  const open = () => {
    if (!isOpen()) {
      focusBeforeOpen = focusOutsideBar();
      setIsOpen(true);
      return;
    }
    const el = inputEl();
    if (el && el.contains(document.activeElement)) {
      setIsOpen(false);
      returnFocus();
      return;
    }
    focusBeforeOpen = focusOutsideBar() ?? focusBeforeOpen;
    el?.focus();
    el?.select();
  };

  const close = () => {
    setIsOpen(false);
    setSubmittedQuery('');
    setActiveIndex(0);
    returnFocus();
  };

  return {
    isOpen,
    query,
    setQuery: (value) => setQuery(value),
    submittedQuery,
    activeIndex,
    hasUnsubmittedChanges: () => query().trim() !== submittedQuery(),
    isPending: () => !!submittedQuery() && source.isFetching(),
    resultsCount: () => source.totalCount?.() ?? source.results().length,
    canNext: () => {
      const len = source.results().length;
      if (len === 0) return false;
      return wrapNext() || activeIndex() < len;
    },
    canPrevious: () => {
      const len = source.results().length;
      if (len === 0) return false;
      return wrapPrevious() || activeIndex() > 1;
    },
    open,
    close,
    submit,
    next,
    previous,
    setInputEl: (el) => setInputEl(el),
  };
}
