import type { MachineDef } from '@macro-inc/machine';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { getNearestEditorFromDOMNode } from 'lexical';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { match } from 'ts-pattern';
import { fireAndForget } from '../util/fireAndForget';

type FindBarSourceContext = {
  isOpen: Accessor<boolean>;
  submittedQuery: Accessor<string>;
  activeIndex: Accessor<number>;
};

type FindBarSource<T> = {
  results: Accessor<T[]>;
  isFetching: Accessor<boolean>;
  navigate: (result: T) => void;
  /** Names a result across lists, so the current match is kept when the list changes. */
  key: (result: T) => string;
  validateText?: (text: string) => boolean;
  totalCount?: Accessor<number | undefined>;
  /** When false, `previous()` stops at index 1. Defaults to true. */
  wrapPrevious?: Accessor<boolean>;
  /** When false, `next()` loads more or stops at the last result. Defaults to true. */
  wrapNext?: Accessor<boolean>;
  /** Resolves after the next page is reflected in `results`. */
  loadNextPage?: () => Promise<unknown>;
};

type PageAdvance = { query: string; key: string };
type PageAdvanceState = { t: 'idle' } | ({ t: 'loading' } & PageAdvance);
type PageAdvanceEvent =
  | ({ t: 'load' } & PageAdvance)
  | { t: 'loaded' }
  | { t: 'cancel' };

const PAGE_ADVANCE: MachineDef<
  PageAdvanceState,
  PageAdvanceEvent,
  PageAdvance
> = {
  idle: {
    on: (_, event) =>
      match(event)
        .with({ t: 'load' }, ({ query, key }) => ({
          state: { t: 'loading' as const, query, key },
        }))
        .with({ t: 'loaded' }, { t: 'cancel' }, () => undefined)
        .exhaustive(),
  },
  loading: {
    on: (state, event) =>
      match(event)
        .with({ t: 'loaded' }, () => ({
          state: { t: 'idle' as const },
          commands: [{ query: state.query, key: state.key }],
        }))
        .with({ t: 'cancel' }, () => ({ state: { t: 'idle' as const } }))
        .with({ t: 'load' }, () => undefined)
        .exhaustive(),
  },
};

/** The find bar, whose own controls are never where the focus returns to. */
const FIND_BAR_SELECTOR = '[data-find-bar]';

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

  // The match find last moved to, in the search it moved in.
  let current: { query: string; key: string; index: number } | undefined;
  const moveTo = (rs: T[], index: number) => {
    pageAdvance.dispatch({ t: 'cancel' });
    const result = rs[index - 1];
    setActiveIndex(index);
    current = { query: submittedQuery(), key: source.key(result), index };
    source.navigate(result);
  };

  // A new search moves to its first match, once the bar shows it. Results that
  // change under the same search (another page, a refetch, a list derived again
  // as live updates arrive, or none for a moment) keep the current match
  // without scrolling to it: the person may have scrolled away, and Enter,
  // Shift+Enter and the arrows move.
  createEffect(
    on([source.results, isOpen], ([rs, open]) => {
      if (!open) return;
      const query = submittedQuery();
      if (current?.query !== query) {
        current = undefined;
        if (rs.length === 0) setActiveIndex(0);
        else moveTo(rs, 1);
        return;
      }
      const { key } = current;
      const kept = rs.findIndex((result) => source.key(result) === key);
      const index = kept >= 0 ? kept + 1 : Math.min(current.index, rs.length);
      setActiveIndex(index);
      if (index > 0) current = { query, key: source.key(rs[index - 1]), index };
    })
  );

  const wrapNext = () => source.wrapNext?.() ?? true;
  const wrapPrevious = () => source.wrapPrevious?.() ?? true;

  const pageAdvance = createSolidMachine<
    PageAdvanceState,
    PageAdvanceEvent,
    PageAdvance
  >({
    initial: { t: 'idle' },
    def: PAGE_ADVANCE,
    scopes: {
      loading: (_, dispatch) => {
        let cancelled = false;
        const loadPage = async () => {
          try {
            await source.loadNextPage?.();
            if (!cancelled) dispatch({ t: 'loaded' });
          } finally {
            if (!cancelled) dispatch({ t: 'cancel' });
          }
        };
        fireAndForget(loadPage(), 'find-bar');
        return () => {
          cancelled = true;
        };
      },
    },
    execute: (request) => {
      if (!isOpen() || submittedQuery() !== request.query) return;
      if (current?.key !== request.key) return;
      const rs = source.results();
      const index = rs.findIndex(
        (result) => source.key(result) === request.key
      );
      if (index < 0) return;
      if (index + 1 < rs.length) moveTo(rs, index + 2);
      else if (wrapNext()) moveTo(rs, 1);
    },
  });

  const next = () => {
    if (pageAdvance.matches('loading')) return;
    const rs = source.results();
    if (rs.length === 0) return;
    if (activeIndex() >= rs.length && !wrapNext()) {
      if (source.loadNextPage && current)
        pageAdvance.dispatch({
          t: 'load',
          query: current.query,
          key: current.key,
        });
      return;
    }
    moveTo(rs, activeIndex() >= rs.length ? 1 : activeIndex() + 1);
  };

  const previous = () => {
    pageAdvance.dispatch({ t: 'cancel' });
    const rs = source.results();
    if (rs.length === 0) return;
    if (activeIndex() <= 1 && !wrapPrevious()) return;
    moveTo(rs, activeIndex() <= 1 ? rs.length : activeIndex() - 1);
  };

  const submit = () => {
    pageAdvance.dispatch({ t: 'cancel' });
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
      pageAdvance.dispatch({ t: 'cancel' });
      setIsOpen(false);
      focus.giveBack();
      return;
    }
    el?.focus();
    el?.select();
  };

  const close = () => {
    pageAdvance.dispatch({ t: 'cancel' });
    current = undefined;
    setIsOpen(false);
    setSubmittedQuery('');
    setActiveIndex(0);
    focus.giveBack();
  };

  return {
    isOpen,
    query,
    setQuery: (value) => {
      pageAdvance.dispatch({ t: 'cancel' });
      setQuery(value);
    },
    submittedQuery,
    activeIndex,
    hasUnsubmittedChanges: () => query().trim() !== submittedQuery(),
    isPending: () => !!submittedQuery() && source.isFetching(),
    resultsCount: () => source.totalCount?.() ?? source.results().length,
    canNext: () => {
      const len = source.results().length;
      if (len === 0) return false;
      return wrapNext() || activeIndex() < len || !!source.loadNextPage;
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
