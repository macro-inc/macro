import { getNearestEditorFromDOMNode } from 'lexical';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';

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

/** The find bar's text field: an input, or an editor that acts as one. */
export type FindBarField = Pick<
  HTMLInputElement,
  'focus' | 'select' | 'contains'
>;

/** How a step was asked for: a held key's repeats, for one. */
export type FindBarStep = {
  /** A key held down repeating, which a view may drop while it catches up. */
  repeat?: boolean;
};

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
  next: (step?: FindBarStep) => void;
  previous: (step?: FindBarStep) => void;
  setInputEl: (el: FindBarField | undefined) => void;
  /**
   * Whether `resultsCount` is every match, or only those found so far while
   * more pages exist ("50+"). Exact when omitted.
   */
  resultsCountIsExact?: Accessor<boolean>;
  /** A step is bringing its match into view, loading what it needs. */
  isRevealing?: Accessor<boolean>;
  /**
   * The position of the match on screen, when it lags the active one while
   * a view reveals the next; the active index when omitted.
   */
  shownIndex?: Accessor<number>;
};

type FindBarControllerOptions = {
  /**
   * Fires synchronously inside `submit()` *before* `submittedQuery` updates.
   * Lets callers run side-effects (e.g. clearing an existing selection)
   * that must complete before downstream results-driven effects run.
   */
  onBeforeSubmit?: () => void;
  /**
   * Takes focus when the bar closes with nowhere to give it back to: nothing
   * had it when the bar opened, as when a menu opens it, or that is gone or
   * hidden.
   */
  fallbackFocus?: () => void;
};

type FindBarFocusOptions = Pick<FindBarControllerOptions, 'fallbackFocus'> & {
  isOpen: Accessor<boolean>;
  inputEl: Accessor<FindBarField | undefined>;
};

export type FindBarFocus = {
  /** Keeps what has the focus now, as the bar opens. */
  remember: () => void;
  /** Gives the focus back, as the bar closes. */
  giveBack: () => void;
};

/**
 * Where a find bar gives the focus back to when it closes, for a bar that
 * keeps its own open state; `createFindBarController` uses it too.
 */
export function createFindBarFocus(options: FindBarFocusOptions): FindBarFocus {
  const { isOpen, inputEl } = options;

  // The bar unmounts with the focus in it, so closing gives the focus back to
  // what had it when the bar opened, or to where the person last came back
  // into the field from. An editor takes it back through
  // its own focus, which keeps its caret where it was: the browser's alone
  // puts the caret at the editor's start.
  let focusOrigin: HTMLElement | undefined;
  const readFocusOrigin = (element: EventTarget | null) =>
    element instanceof HTMLElement &&
    element !== document.body &&
    !element.closest(FIND_BAR_SELECTOR)
      ? element
      : undefined;
  const returnFocus = () => {
    const origin = focusOrigin;
    focusOrigin = undefined;
    if (origin?.isConnected) {
      origin.focus({ preventScroll: true });
      if (origin.isContentEditable)
        getNearestEditorFromDOMNode(origin)?.focus();
    }
    if (!origin || document.activeElement !== origin) options.fallbackFocus?.();
  };
  createEffect(() => {
    if (!isOpen()) return;
    // Only coming back into the field moves the return target. The field's
    // first focus can come from a control that took the focus after the bar
    // opened, as a modal menu's button does when the menu closes.
    let leftField = false;
    const inField = (node: EventTarget | null) =>
      node instanceof Node && !!inputEl()?.contains(node);
    const onFocusOut = (event: FocusEvent) => {
      if (inField(event.target) && !inField(event.relatedTarget))
        leftField = true;
    };
    const onFocusIn = (event: FocusEvent) => {
      if (!leftField || !inField(event.target)) return;
      leftField = false;
      focusOrigin = readFocusOrigin(event.relatedTarget) ?? focusOrigin;
    };
    document.addEventListener('focusout', onFocusOut, true);
    document.addEventListener('focusin', onFocusIn, true);
    onCleanup(() => {
      document.removeEventListener('focusout', onFocusOut, true);
      document.removeEventListener('focusin', onFocusIn, true);
    });
  });

  return {
    remember: () => {
      focusOrigin = readFocusOrigin(document.activeElement);
    },
    giveBack: returnFocus,
  };
}

export function createFindBarController<T>(
  makeSource: (ctx: FindBarSourceContext) => FindBarSource<T>,
  options: FindBarControllerOptions = {}
): FindBarController {
  const [isOpen, setIsOpen] = createSignal(false);
  const [query, setQuery] = createSignal('');
  const [submittedQuery, setSubmittedQuery] = createSignal('');
  const [activeIndex, setActiveIndex] = createSignal(0);
  const [inputEl, setInputEl] = createSignal<FindBarField>();
  const focus = createFindBarFocus({
    isOpen,
    inputEl,
    fallbackFocus: options.fallbackFocus,
  });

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
      focus.remember();
      setIsOpen(true);
      return;
    }
    const el = inputEl();
    if (el && el.contains(document.activeElement)) {
      setIsOpen(false);
      focus.giveBack();
      return;
    }
    el?.focus();
    el?.select();
  };

  const close = () => {
    setIsOpen(false);
    setSubmittedQuery('');
    setActiveIndex(0);
    focus.giveBack();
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

type LiveFindBarSourceContext = {
  isOpen: Accessor<boolean>;
  /** The typed text, trimmed, as it changes: no Enter needed. */
  query: Accessor<string>;
  /** The active match's 1-based position in the results, 0 for none. */
  activeIndex: Accessor<number>;
};

type LiveFindBarSource<T> = {
  /** Every match known so far, in the order the bar steps through them. */
  results: Accessor<readonly T[]>;
  /** What keeps the active match while matches arrive around it. */
  keyOf: (result: T) => string;
  /** More matches are still coming. */
  isFetching: Accessor<boolean>;
  /** How many matches there are in all, when more exist than are listed. */
  totalCount?: Accessor<number | undefined>;
  /** Whether the total is exact, or only the matches found so far. */
  totalIsExact?: Accessor<boolean>;
  /** Shows a match: the only thing that may move the view. */
  navigate: (result: T) => void;
  /** When false, `previous()` stops at the first match. Defaults to true. */
  wrapPrevious?: Accessor<boolean>;
  /** When false, `next()` stops at the last match. Defaults to true. */
  wrapNext?: Accessor<boolean>;
};

type LiveFindBarControllerOptions = {
  /**
   * Takes the focus as the bar closes, in place of what had it when the bar
   * opened: a view whose find returns to its content.
   */
  focusOnClose?: () => void;
  /** Stops the source's work as the bar closes, however it closes. */
  onClose?: () => void;
};

export type LiveFindBarController<T> = FindBarController & {
  /** The match Enter last moved to, while it is still a match. */
  activeResult: Accessor<T | undefined>;
};

/**
 * A find bar that finds as the person types. Typing only updates the
 * matches: nothing navigates until Enter (or a step key) moves to one, and
 * the match moved to stays active as more matches arrive around it.
 */
export function createLiveFindBarController<T>(
  makeSource: (ctx: LiveFindBarSourceContext) => LiveFindBarSource<T>,
  options: LiveFindBarControllerOptions = {}
): LiveFindBarController<T> {
  const [isOpen, setIsOpen] = createSignal(false);
  const [query, setQueryText] = createSignal('');
  const [activeKey, setActiveKey] = createSignal<string>();
  const [inputEl, setInputEl] = createSignal<FindBarField>();
  const focus = createFindBarFocus({ isOpen, inputEl });
  const trimmed = () => query().trim();

  // The source reads the active position, which reads its results.
  let readActiveIndex: Accessor<number> = () => 0;
  const source = makeSource({
    isOpen,
    query: trimmed,
    activeIndex: () => readActiveIndex(),
  });

  const activeIndex = createMemo(() => {
    const key = activeKey();
    if (key === undefined) return 0;
    return source.results().findIndex((r) => source.keyOf(r) === key) + 1;
  });
  readActiveIndex = activeIndex;
  const activeResult = () => {
    const index = activeIndex();
    return index === 0 ? undefined : source.results()[index - 1];
  };

  const wrapNext = () => source.wrapNext?.() ?? true;
  const wrapPrevious = () => source.wrapPrevious?.() ?? true;

  const moveTo = (rs: readonly T[], index: number) => {
    const result = rs[index - 1];
    setActiveKey(source.keyOf(result));
    source.navigate(result);
  };

  const next = () => {
    const rs = source.results();
    if (rs.length === 0) return;
    const current = activeIndex();
    if (current >= rs.length && !wrapNext()) return;
    moveTo(rs, current >= rs.length ? 1 : current + 1);
  };

  const previous = () => {
    const rs = source.results();
    if (rs.length === 0) return;
    const current = activeIndex();
    if (current === 1 && !wrapPrevious()) return;
    // From no match, the last one only when it is truly the last.
    if (current === 0) moveTo(rs, wrapPrevious() ? rs.length : 1);
    else moveTo(rs, current === 1 ? rs.length : current - 1);
  };

  // The text kept from the last find is selected as the bar opens again,
  // so typing replaces it, as a browser's find bar does.
  let selectOnConnect = false;
  const open = () => {
    if (!isOpen()) {
      focus.remember();
      setIsOpen(true);
      // A bar kept mounted while closed has its field already: focus it
      // once it shows; otherwise as the field connects.
      const el = inputEl();
      if (!el) selectOnConnect = true;
      else
        queueMicrotask(() => {
          if (!isOpen() || inputEl() !== el) return;
          el.focus();
          el.select();
        });
      return;
    }
    const el = inputEl();
    if (el && el.contains(document.activeElement)) {
      close();
      return;
    }
    el?.focus();
    el?.select();
  };

  const close = () => {
    setIsOpen(false);
    setActiveKey(undefined);
    options.onClose?.();
    if (options.focusOnClose) options.focusOnClose();
    else focus.giveBack();
  };

  const resultsCount = () =>
    Math.max(source.totalCount?.() ?? 0, source.results().length);

  return {
    isOpen,
    query,
    // New text is a new find: no match is active until a step moves to one.
    setQuery: (value) => {
      setQueryText(value);
      setActiveKey(undefined);
    },
    submittedQuery: trimmed,
    activeIndex,
    hasUnsubmittedChanges: () => false,
    // Nothing to count yet while the first matches are on their way.
    isPending: () =>
      !!trimmed() && source.results().length === 0 && source.isFetching(),
    resultsCount,
    resultsCountIsExact: () => source.totalIsExact?.() ?? true,
    canNext: () => {
      const len = source.results().length;
      if (len === 0) return false;
      return wrapNext() || activeIndex() < len;
    },
    canPrevious: () => {
      const len = source.results().length;
      if (len === 0) return false;
      return wrapPrevious() || activeIndex() !== 1;
    },
    open,
    close,
    // The search button steps, as Enter does.
    submit: next,
    next,
    previous,
    setInputEl: (el) => {
      setInputEl(el);
      if (!el || !selectOnConnect) return;
      selectOnConnect = false;
      // After the field's own focus as it mounts.
      queueMicrotask(() => {
        if (inputEl() !== el) return;
        el.focus();
        el.select();
      });
    },
    activeResult,
  };
}
