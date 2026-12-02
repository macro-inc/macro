import type { ListSearchSuggestions } from '@app/components/view-shell/list-search-keys';
import { searchTextRuns } from '@app/components/view-shell/search-operator-text';
import { nameAsTyped } from '@app/components/view-shell/search-terms';
import {
  nameTextAtEnd,
  nameWordsAtEnd,
  peopleNamedBy,
} from '@app/components/view-shell/trailing-name';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  completeEmailSearchOperator,
  EMAIL_SEARCH_VIEWS_LEFT_OUT,
  type EmailSearchLabel,
  type EmailSearchOperatorCompletion,
  type EmailSearchPerson,
  emailSearchCompletionText,
  isEmailUnsearchedFolder,
  matchEmailSearchLabels,
  type TypedEmailSearchValue,
  typedEmailSearchValue,
  wordFilterAtEnd,
} from './email-search-operators';
import {
  completeEmailSearch,
  type EmailSearchScopeId,
  emailSearchScopesStartingWith,
  parseEmailSearch,
} from './email-search-scope';
import {
  createRecentEmailSearches,
  matchRecentSearches,
} from './recent-searches';

export const SEARCH_SUGGESTIONS_LIST_ID = 'email-search-suggestions';
export const searchSuggestionOptionId = (index: number) =>
  `${SEARCH_SUGGESTIONS_LIST_ID}-${index}`;

/** A handful stays above the results without pushing them off screen. */
const MAX_LISTED = 5;

/**
 * An `in:` being typed as the field's last token, or a `-in:` that leaves a
 * view out: the view's name so far.
 */
const TYPED_FILTER = /^(-?)in:(\S*)$/i;

/** A row under the search field. */
export type EmailSearchSuggestion =
  | { kind: 'recent'; search: string }
  | { kind: 'view'; scope: EmailSearchScopeId; exclude: boolean }
  | EmailSearchOperatorCompletion;

/** The token typed at the end of the field, with the text before it. */
function typedToken(text: string) {
  const token = searchTextRuns(text).at(-1);
  if (!token || /^\s/.test(token)) return undefined;
  return { before: text.slice(0, text.length - token.length), token };
}

/**
 * The person or label being named at the end of the field (`from:an`,
 * `label:trav`, `in:trav`), so the rows can look people and labels up.
 */
export function emailSearchValueBeingTyped(
  text: string
): TypedEmailSearchValue | undefined {
  const token = typedToken(text)?.token;
  return token ? typedEmailSearchValue(token) : undefined;
}

/**
 * The word to look people up by while a name is typed at the end of the
 * field (`ana`, `pine martin`), so the rows can offer mail from or to them:
 * its last word, as the Search field looks them up.
 */
export function emailSearchNameBeingTyped(text: string): string | undefined {
  return nameWordsAtEnd(text)?.at(-1);
}

/** What a row names, which stays the same as rows load around it. */
function suggestionKey(row: EmailSearchSuggestion | undefined) {
  if (!row) return undefined;
  return match(row)
    .with({ kind: 'recent' }, ({ search }) => `recent:${search}`)
    .with(
      { kind: 'view' },
      ({ scope, exclude }) => `view:${exclude ? '-' : ''}${scope}`
    )
    .with(
      { kind: 'operator' },
      { kind: 'value' },
      { kind: 'person' },
      { kind: 'label' },
      { kind: 'word' },
      (completion) =>
        `${completion.kind}:${emailSearchCompletionText(completion)}`
    )
    .exhaustive();
}

export type EmailSearchSuggestions = ListSearchSuggestions & {
  /**
   * Rows to list, only while the field has focus: the views an `in:` being
   * typed can name; otherwise the operators that finish the token being
   * typed (`sub` gives `subject:`, `is:` its values), then recent searches.
   */
  listed: Accessor<EmailSearchSuggestion[]>;
  focused: Accessor<boolean>;
  setFocused: (focused: boolean) => void;
  /** Enter in the field runs the typed search, so it is remembered. */
  commit: () => void;
  /**
   * A picked search has no results yet when the keyboard moves to the list,
   * so the list takes its first row once they arrive. Typing again cancels.
   */
  awaitsPickedResults: Accessor<boolean>;
  pickedResultsTaken: () => void;
};

/**
 * The rows offered under Email's search field. A search is remembered, with
 * its `in:` filter, once the person settles on it: Enter, a picked recent
 * search, opening a thread while it is on screen, or leaving the field with
 * its own results on screen. Not on every keystroke, nor when another window
 * or app takes the focus.
 */
export function createEmailSearchSuggestions(options: {
  userId: Accessor<string | undefined>;
  search: Accessor<string>;
  setSearch: (search: string) => void;
  /**
   * The list shows the typed search's own results, at least one, not rows
   * kept on screen from the search before.
   */
  hasResults: Accessor<boolean>;
  /** The thread the list last opened, a new value each time. */
  openedThread: Accessor<{ id: string } | undefined>;
  /**
   * Whether a thread is one of the typed search's own results, not a row
   * kept on screen from the search before.
   */
  isResult: (threadId: string) => boolean;
  /** Whether the person has the view, such as Focus behind its flag. */
  scopeAvailable: (scope: EmailSearchScopeId) => boolean;
  /**
   * The people matching what is typed after `from:`, `to:`, `cc:` or `bcc:`
   * ({@link emailSearchValueBeingTyped}), best first.
   */
  people?: Accessor<readonly EmailSearchPerson[]>;
  /** The person's mailbox labels and tags, for `label:` and `in:`. */
  labels?: Accessor<readonly EmailSearchLabel[]>;
}): EmailSearchSuggestions {
  const recent = createRecentEmailSearches(options.userId);
  const [focused, setFocusedState] = createSignal(false);
  // Each edit of the search is a new object, so a row picked out by the
  // keyboard before an edit no longer counts, even when the edit brings the
  // same text back: typing changes the rows under it. Between edits the row
  // is followed by what it names, as people and labels load around it.
  const searchEdit = createMemo(() => ({ search: options.search() }));
  const [activeRow, setActiveRow] = createSignal<{
    key: string | undefined;
    edit: { search: string };
  }>({ key: undefined, edit: searchEdit() });
  const setActive = (index: number) =>
    setActiveRow({ key: suggestionKey(listed()[index]), edit: searchEdit() });
  const active = () => {
    const row = activeRow();
    if (row.edit !== searchEdit() || row.key === undefined) return -1;
    return listed().findIndex(
      (listedRow) => suggestionKey(listedRow) === row.key
    );
  };
  const [awaitsPickedResults, setAwaitsPickedResults] = createSignal(false);

  // The text split at an `in:` being typed at its end, outside quotes.
  const typedFilter = () => {
    const typed = typedToken(options.search());
    if (!typed || typed.token.includes('"')) return undefined;
    const parts = TYPED_FILTER.exec(typed.token);
    if (!parts) return undefined;

    return {
      before: typed.before,
      exclude: parts[1] === '-',
      prefix: parts[2] ?? '',
    };
  };

  // After `in:`, a label named like the start of a view (Archive, Draft)
  // would stay a view still being typed, and one named Trash or Spam would
  // name that folder, so neither searches the label; those are reached with
  // `label:`.
  const labelRows = (key: 'label' | 'in', exclude: boolean, typed: string) =>
    matchEmailSearchLabels(options.labels?.() ?? [], typed)
      .filter(
        (label) =>
          key !== 'in' ||
          (emailSearchScopesStartingWith(nameAsTyped(label.name)).length ===
            0 &&
            !isEmailUnsearchedFolder(nameAsTyped(label.name).toLowerCase()))
      )
      .slice(0, MAX_LISTED)
      .map((label) => ({ kind: 'label' as const, key, exclude, label }));

  // People or labels after an operator that names them, else what finishes
  // an operator's name or a short list of values.
  const completeTypedToken = (token: string): EmailSearchSuggestion[] => {
    const naming = typedEmailSearchValue(token);
    if (naming?.kind === 'person') {
      return (options.people?.() ?? []).slice(0, MAX_LISTED).map((person) => ({
        kind: 'person',
        key: naming.key,
        exclude: naming.exclude,
        person,
      }));
    }
    if (naming?.kind === 'label') {
      return labelRows(naming.key, naming.exclude, naming.value);
    }
    return completeEmailSearchOperator(token);
  };

  // Remembered as it searched, without an operator still being typed.
  const remember = (search = options.search()) => {
    if (parseEmailSearch(search).query) recent.add(completeEmailSearch(search));
  };

  // A last word the rows offer to finish as an operator's name (`bef` for
  // `before:`) is most likely on its way to one, not the word searched for.
  const typesOperatorName = (search: string) => {
    const token = typedToken(search)?.token;
    return (
      token !== undefined &&
      completeEmailSearchOperator(token).some((row) => row.kind === 'operator')
    );
  };

  // Another window or app taking the focus blurs the field too, but the
  // page then has no focus: the person comes back to the field as it was.
  // The field also says it was left as it unmounts, while the view whose
  // list holds the results is being torn down. Reading the list then runs
  // its computations again as they are disposed, which fails the navigation
  // that is leaving the view, so the list is read once the teardown is over.
  const leave = () => {
    if (!document.hasFocus()) return;

    const search = options.search();
    queueMicrotask(() => {
      if (options.hasResults() && !typesOperatorName(search)) remember(search);
    });
  };

  // A thread opened from the search's results settles it, whether or not the
  // field saw a blur first (iOS keeps focus in it for a tap on a row).
  createEffect(
    on(
      options.openedThread,
      (thread) => {
        if (thread !== undefined && options.isResult(thread.id)) remember();
      },
      { defer: true }
    )
  );

  // A name typed at the end offers the mail from and to the people it
  // names, whole names first, not someone whose name starts like its last
  // word, as the Search field offers them.
  const namedPersonRows = (): EmailSearchSuggestion[] => {
    const search = options.search();
    const words = nameWordsAtEnd(search);
    if (!words) return [];
    const named = peopleNamedBy(options.people?.() ?? [], words);
    if (named.count === 0) return [];
    const replaces = nameTextAtEnd(search, named.count);
    return named.people.flatMap((person) =>
      (['from', 'to'] as const).map(
        (key): EmailSearchSuggestion => ({
          kind: 'person',
          key,
          exclude: false,
          person,
          byName: true,
          replaces,
        })
      )
    );
  };

  const listed = createMemo((): EmailSearchSuggestion[] => {
    if (!focused()) return [];

    const typing = typedFilter();
    if (typing) {
      const prefix = typing.prefix.toLowerCase();
      const scopes = typing.exclude
        ? EMAIL_SEARCH_VIEWS_LEFT_OUT.filter((scope) =>
            scope.startsWith(prefix)
          )
        : emailSearchScopesStartingWith(prefix);
      const views = scopes.filter(options.scopeAvailable).map(
        (scope): EmailSearchSuggestion => ({
          kind: 'view',
          scope,
          exclude: typing.exclude,
        })
      );
      // Labels follow the views once a name is started.
      const labels = prefix ? labelRows('in', typing.exclude, prefix) : [];
      return [...views, ...labels];
    }

    // The filter a plain word stands for comes first, then the operators
    // whose names or values finish what is typed, then people it names.
    const token = typedToken(options.search())?.token;
    const word = wordFilterAtEnd(options.search());
    // A view alone (`sent` gives `in:sent`) runs no search of its own, so it
    // is offered only beside other words.
    const searchesWithWord =
      word !== undefined &&
      parseEmailSearch(
        `${options.search().slice(0, -word.typed.length)}${word.filter}`
      ).query !== '';
    const wordRows: EmailSearchSuggestion[] =
      word && searchesWithWord ? [{ kind: 'word', ...word }] : [];
    const completions = token
      ? [...wordRows, ...completeTypedToken(token), ...namedPersonRows()]
      : [];
    const recentRows = matchRecentSearches(
      recent.recent(),
      options.search()
    ).map((search): EmailSearchSuggestion => ({ kind: 'recent', search }));
    return [...completions, ...recentRows].slice(0, MAX_LISTED);
  });

  return {
    listed,
    focused,
    setFocused: (next) => {
      // A field without the focus has nothing to leave: one unmounted
      // unused, or one already left.
      if (!next && !focused()) return;

      if (next) setAwaitsPickedResults(false);
      else leave();

      // No row stays active. Set without reading the rows, which this also
      // does while the view is torn down.
      setActiveRow({ key: undefined, edit: searchEdit() });
      setFocusedState(next);
    },
    commit: () => remember(),
    listId: SEARCH_SUGGESTIONS_LIST_ID,
    activeId: () => {
      const index = active();
      return index < 0 ? undefined : searchSuggestionOptionId(index);
    },
    count: () => listed().length,
    active,
    setActive,
    editsQuery: (index) => {
      const kind = listed()[index]?.kind;
      return kind !== undefined && kind !== 'recent';
    },
    pick: (index) => {
      const suggestion = listed()[index];
      if (!suggestion) return;

      match(suggestion)
        .with({ kind: 'recent' }, ({ search }) => {
          options.setSearch(search);
          recent.add(search);
          setAwaitsPickedResults(true);
        })
        // The view replaces the `in:` being typed, where it was typed.
        .with({ kind: 'view' }, ({ scope, exclude }) => {
          const before = typedFilter()?.before ?? '';
          const minus = exclude ? '-' : '';
          options.setSearch(`${before}${minus}in:${scope} `);
          setActive(-1);
        })
        // A filter replaces the plain words it stands for.
        .with({ kind: 'word' }, (row) => {
          const text = options.search();
          options.setSearch(
            `${text.slice(0, text.length - row.typed.length)}${emailSearchCompletionText(row)}`
          );
          setActive(-1);
        })
        // An operator, a person or a label replaces the token it finishes;
        // a person offered by name, the whole name typed.
        .with(
          { kind: 'operator' },
          { kind: 'value' },
          { kind: 'person' },
          { kind: 'label' },
          (completion) => {
            const text = options.search();
            const before =
              completion.kind === 'person' && completion.replaces
                ? text.slice(0, text.length - completion.replaces.length)
                : (typedToken(text)?.before ?? '');
            options.setSearch(
              `${before}${emailSearchCompletionText(completion)}`
            );
            setActive(-1);
          }
        )
        .exhaustive();
    },
    awaitsPickedResults,
    pickedResultsTaken: () => setAwaitsPickedResults(false),
  };
}
