import { listFindEnabled } from '@app/components/list/find/use-list-find-hotkeys';
import { goToFirstRow } from '@app/components/view-shell/list-search-keys';
import {
  type SearchOperatorCompletion,
  type SearchOperatorPerson,
  searchNameBeingTyped,
  searchOperatorBeingTyped,
  searchOperatorCompletions,
  searchOperatorTypedWhole,
  searchPersonValueContinued,
  searchTokenAtEnd,
} from '@app/features/next-soup/core/search-operator-completions';
import { searchOperatorKnownNames } from '@app/features/next-soup/core/search-operator-filters';
import type {
  SearchOperatorBinding,
  SearchOperatorKnownNames,
  SearchOperatorScope,
} from '@app/features/next-soup/core/search-operators';
import { useSoup } from '@app/features/next-soup/soup-context';
import { registerSearchSplit } from '@app/features/next-soup/soup-view/search-controllers';
import { useSoupView } from '@app/features/next-soup/soup-view/soup-view-context';
import { t } from '@app/lib/i18n';
import { useEntryState } from '@components/app/split-layout/entry-state';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { buildConfig } from '@core/component/LexicalMarkdown/builder/MarkdownConfigBuilder';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import type { EditorControls } from '@core/component/LexicalMarkdown/builder/types';
import { IS_MAC } from '@core/constant/isMac';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { TOKENS } from '@core/hotkey/tokens';
import type { ValidHotkey } from '@core/hotkey/types';
import { typesAnAddress } from '@core/util/member-address-match';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import XIcon from '@icon/system/regular/x.svg?component-solid';
import { markdownToSearchText } from '@macro-inc/lexical-core/utils/parsers';
import { cn, Hotkey, Tooltip } from '@ui';
import {
  $getRoot,
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  $isTextNode,
  $selectAll,
  COMMAND_PRIORITY_CRITICAL,
  COMMAND_PRIORITY_HIGH,
  CONTROLLED_TEXT_INSERTION_COMMAND,
  FORMAT_TEXT_COMMAND,
  KEY_ARROW_DOWN_COMMAND,
  KEY_ARROW_UP_COMMAND,
  KEY_ENTER_COMMAND,
  type LexicalNode,
  PASTE_COMMAND,
  SELECTION_INSERT_CLIPBOARD_NODES_COMMAND,
} from 'lexical';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  on,
  onCleanup,
  onMount,
  Show,
  untrack,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { createSearchOperatorLookup } from '../search-operator-lookup';
import { searchOperatorHighlights } from './search-operator-highlight';
import {
  clippingBox,
  SearchOperatorSuggestions,
} from './search-operator-suggestions';
import {
  createSearchOperatorValues,
  createSearchPeopleValues,
} from './search-operator-values';

/**
 * `inline` draws the editor alone, with no pill, icon or clear button, for a
 * bar that frames the field itself (find in a channel). Its rows span that
 * bar: they sit under the nearest positioned box around the field.
 */
type SearchbarVariant = 'filled' | 'secondary' | 'inline';

/**
 * What Enter, Escape and the arrows do when no suggestion row takes them, for
 * a host that owns those keys: find in a channel submits and steps through
 * its matches.
 */
type SearchbarKeys = {
  enter: (event: KeyboardEvent) => void;
  escape: () => void;
  arrow: (direction: 'up' | 'down') => void;
};
interface SoupSearchbarProps {
  variant?: SearchbarVariant;
  autoFocus?: boolean;
  onDismiss?: () => void;
  placeholder?: string;
  initialValue?: string;
  /** Offer the search operators as they are typed. */
  operators?: boolean;
  /**
   * Where the suggestion rows are listed: in the page's flow above the
   * results, as Mail lists its own, so they move the results down rather
   * than cover them. Without one they sit under the field, inside whatever
   * holds it (Command K's card).
   */
  suggestionsHost?: Accessor<HTMLElement | undefined>;
}

/** Escape never clears: it closes the suggestions, then leaves the field. */
type ClearSearchHotkey = Exclude<ValidHotkey, 'escape'>;

// On a Mac, Cmd+Backspace clears the whole field, as it deletes back to the
// line's start in any field. Elsewhere Ctrl+Backspace keeps deleting a word.
export const CLEAR_SEARCH_HOTKEY: ClearSearchHotkey | undefined = IS_MAC
  ? 'cmd+backspace'
  : undefined;

// Both pill variants draw the shared SearchBar pill; they differ only in
// emphasis. The inline variant draws no pill.
const variantStyles: Record<SearchbarVariant, string> = {
  filled: 'text-ink-muted focus-within:text-ink',
  secondary: 'text-ink-muted hover:text-ink focus-within:text-ink',
  inline: 'text-ink',
};

/** Least room an inline menu keeps, about three rows; past it, what holds
 * the field scrolls instead. */
const MIN_MENU_ROOM = 112;

/** The gap between the field and its menu, with a little space to spare. */
const MENU_GAP = 12;
// A tap fires its pointer events before the mouse events that move focus, and
// a native context menu can swallow a press's release.
const PRESS_STARTS = ['pointerdown', 'mousedown'] as const;
const PRESS_ENDS = [
  'pointerup',
  'mouseup',
  'pointercancel',
  'contextmenu',
] as const;

/** One edit of the field's text. */
type FieldEdit = { text: string };

/** The suggestion row the keyboard picked out, for the edit it was picked in. */
type ActiveRow = { edit: FieldEdit | undefined; index: number };

const NO_ACTIVE_ROW: ActiveRow = { edit: undefined, index: -1 };

/**
 * How far down what sits inside `element` can be seen: to the edge of the
 * nearest box around it that clips what overflows it, inside that box's
 * padding, or to the bottom of the window.
 */
function visibleBottom(element: HTMLElement): number {
  const box = clippingBox(element);
  if (!box) return window.innerHeight;
  return Math.min(
    window.innerHeight,
    box.getBoundingClientRect().bottom -
      (Number.parseFloat(getComputedStyle(box).paddingBottom) || 0)
  );
}

/** The room below `field` for its menu, down to where it can be seen. */
function roomBelow(field: HTMLElement): number {
  return Math.max(
    MIN_MENU_ROOM,
    Math.floor(
      visibleBottom(field) - field.getBoundingClientRect().bottom - MENU_GAP
    )
  );
}

/**
 * The room for rows listed in the page's flow inside `frame`, from inside its
 * top edge and padding down to where it can be seen, less its bottom ones. A
 * split doesn't scroll, so they never take more, however little that is.
 */
function roomListed(frame: HTMLElement): number {
  const style = getComputedStyle(frame);
  const edges = [
    style.paddingTop,
    style.paddingBottom,
    style.borderTopWidth,
    style.borderBottomWidth,
  ].reduce((sum, size) => sum + (Number.parseFloat(size) || 0), 0);
  return Math.max(
    0,
    Math.floor(visibleBottom(frame) - frame.getBoundingClientRect().top - edges)
  );
}

/**
 * The field's text as typed: its markdown flattened, with the backslashes
 * markdown puts before punctuation taken back out, so `status:in_progress`
 * reaches the search as typed rather than as `in\\_progress`.
 */
export const searchTextOf = (markdown: string) =>
  markdownToSearchText(markdown).replace(/\\([!-/:-@[-`{-~])/g, '$1');

/**
 * A plain query as the editor's markdown. Its addresses stay text: imported,
 * `from:ana@example.com` or `<ana@example.com>` would become a mail link that
 * swallows the space typed after it. The field only ever imports plain text,
 * never mention markup, so every `@` is escaped.
 */
const queryMarkdown = (query: string) => query.replaceAll('@', '\\@');

/**
 * Inserts what a paste or drop carries as words on one line, its formatting
 * and line breaks left behind.
 */
function $insertPlainText(data: DataTransfer | null) {
  const carried = data?.getData('text/plain') || data?.getData('text/uri-list');
  const text = carried?.replace(/\s+/g, ' ');
  if (!text) return;
  if (!$isRangeSelection($getSelection())) $getRoot().selectEnd();
  const selection = $getSelection();
  if ($isRangeSelection(selection)) selection.insertText(text);
}

/**
 * The words of nodes the editor would insert, on one line: inline content
 * runs on as it reads (bold `bud` then `get` is `budget`), and blocks are
 * apart by a space.
 */
function $plainWordsOf(nodes: readonly LexicalNode[]): string {
  let text = '';
  let afterBlock = false;
  for (const node of nodes) {
    const block = $isElementNode(node) && !node.isInline();
    if (text && (block || afterBlock)) text += ' ';
    text += node.getTextContent();
    afterBlock = block;
  }
  return text.replace(/\s+/g, ' ');
}

/** Split-owned history, focus shortcuts and navigation around the shared search input. */
export function SoupSearchbar(props: SoupSearchbarProps) {
  const {
    searchText,
    setSearchText,
    searchBindings,
    setSearchBindings,
    setSearchPaused,
    queryFilters,
    provideOperatorLookup,
    provideSearchFieldFocus,
    tagFilter,
    typedSearch,
  } = useSoupView();
  const operatorLookup = createSearchOperatorLookup(tagFilter, searchText);
  provideOperatorLookup(operatorLookup);
  // Changes as names load, so the field redraws them whole from then.
  const knownNames = createMemo(() =>
    searchOperatorKnownNames(operatorLookup())
  );
  onCleanup(() => provideOperatorLookup(undefined));
  provideSearchFieldFocus(() => {
    if (!controls) return;
    controls.focus();
    controls.getLexical().update(() => $getRoot().selectEnd());
  });
  onCleanup(() => provideSearchFieldFocus(undefined));
  const soup = useSoup();
  const panel = useSplitPanelOrThrow();
  const persisted = panel.handle.currentEntryState()?.['search.text'];
  const initialValue =
    typeof persisted === 'string'
      ? persisted
      : searchText() || props.initialValue || '';
  if (searchText() !== initialValue) setSearchText(initialValue);
  // The field's own markup, so going Back to this entry brings its pills back.
  const [fieldMarkdown, setFieldMarkdown] = useEntryState<string>(
    'search.markdown',
    { default: '' }
  );
  let controls: EditorControls | undefined;
  const focusField = () => {
    if (!controls) return false;
    controls.focus();
    controls.getLexical().update(() => $selectAll());
    return true;
  };
  // With find in lists, Cmd+F finds in the results (`useListFindHotkeys`
  // runs first) and Cmd+Shift+F takes the query field.
  const hotkey = registerHotkey({
    hotkey: 'cmd+f',
    scopeId: panel.splitHotkeyScope,
    registrationType: 'add',
    description: 'Search',
    runWithInputFocused: true,
    keyDownHandler: focusField,
  });
  const listSearchHotkey = registerHotkey({
    hotkey: 'shift+cmd+f',
    hotkeyToken: TOKENS.soup.searchList,
    scopeId: panel.splitHotkeyScope,
    registrationType: 'add',
    description: 'Search',
    runWithInputFocused: true,
    condition: listFindEnabled,
    keyDownHandler: focusField,
  });
  onMount(() => {
    const content = panel.handle.content();
    if (content.type !== 'component' || content.id !== 'search') return;
    onCleanup(
      registerSearchSplit(panel.handle.id, {
        applyOverrides: ({ query, bindings, filters, clientFilters }) => {
          batch(() => {
            setSearchBindings(bindings ?? []);
            controls?.setMarkdown(queryMarkdown(query));
            setFieldMarkdown(queryMarkdown(query));
            controls?.getLexical().update(() => $getRoot().selectEnd());
            controls?.blur();
            setSearchText(query);
            queryFilters.replace(filters);
            soup.predicates.set(clientFilters);
          });
          queueMicrotask(() =>
            panel.panelRef()?.focus({ preventScroll: true })
          );
        },
        focus: () => {
          setTimeout(() => controls?.focus());
        },
      })
    );
  });
  // The field reads operators from its first render, so it mounts again if
  // typed search turns on or off while it is open.
  const field = (operators: boolean) => (
    <SearchbarInput
      {...props}
      operators={operators}
      clearCommand={{ hotkey: CLEAR_SEARCH_HOTKEY }}
      bindings={searchBindings()}
      knownNames={knownNames()}
      onBind={(binding) =>
        // A channel picked again for the same token replaces the one before.
        setSearchBindings([
          ...searchBindings().filter((bound) => bound.token !== binding.token),
          binding,
        ])
      }
      value={searchText()}
      initialValue={untrack(searchText)}
      initialMarkdown={untrack(fieldMarkdown)}
      onMarkdownChange={setFieldMarkdown}
      onChange={setSearchText}
      onPauseChange={setSearchPaused}
      // The first press lands on the first result, as Mail's field does.
      focusResults={() => {
        if (!goToFirstRow()) return false;
        panel.panelRef()?.focus({ preventScroll: true });
        return true;
      }}
      leaveToResults={() => panel.panelRef()?.focus({ preventScroll: true })}
      shortcut={
        listFindEnabled() ? listSearchHotkey.hotkey() : hotkey.hotkey()
      }
      onConnect={(value) => {
        controls = value;
      }}
    />
  );
  return (
    <Show when={typedSearch()} fallback={field(false)}>
      {field(true)}
    </Show>
  );
}

/** The global Search editor, usable without a soup view or split context. */
export function SearchbarInput(
  props: SoupSearchbarProps & {
    value: string;
    onChange: (value: string) => void;
    onPauseChange?: (paused: boolean) => void;
    onConnect?: (controls: EditorControls) => void;
    /** Cmd/Ctrl+Enter, which otherwise leaves the field like Enter. */
    onSubmit?: () => void;
    shortcut?: string;
    label?: string;
    /** What openers' tokens in the field stand for, drawn as operators. */
    bindings?: readonly SearchOperatorBinding[];
    /** What the field searches, when less than everything. */
    scope?: SearchOperatorScope;
    /**
     * The people a scoped field offers for what is typed after its person
     * operator (a channel's members), in place of the person's contacts.
     */
    people?: (typed: string) => readonly SearchOperatorPerson[];
    /** The tag and channel names it reads whole when typed across words. */
    knownNames?: SearchOperatorKnownNames;
    /**
     * Keeps what a picked row's token stands for, for a host that keeps
     * bindings: a channel picked from several of one name is that one.
     */
    onBind?: (binding: SearchOperatorBinding) => void;
    keys?: SearchbarKeys;
    /**
     * Moves the keyboard to the first result for an ArrowDown past the field;
     * false when there is none to land on, so the key stays in the field.
     */
    focusResults?: () => boolean;
    /**
     * Hands the keyboard to the results when Escape leaves the field, without
     * moving their highlighted row.
     */
    leaveToResults?: () => void;
    /** The field's markup as it was last kept, pills included. */
    initialMarkdown?: string;
    /** The field's markup as it changes, for a host that keeps it. */
    onMarkdownChange?: (markdown: string) => void;
    /**
     * Lists Clear search in Command K, and clears what is typed with `hotkey`
     * from the field. Escape never clears: it closes open suggestions, then
     * leaves the field.
     */
    clearCommand?: { hotkey?: ClearSearchHotkey };
  }
) {
  // Keep rich editor markup separate from the plain query acknowledged by the
  // host. A field opened again gets back its own markup, pills included,
  // while that still reads as the query the host kept.
  const [markdown, setMarkdown] = createSignal(
    untrack(() => {
      const query = props.initialValue ?? props.value;
      const kept = props.initialMarkdown;
      return kept && searchTextOf(kept).trim() === searchTextOf(query).trim()
        ? kept
        : queryMarkdown(query);
    })
  );
  let acknowledgedQuery = searchTextOf(props.value).trim();

  // The operator rows offered for what is typed at the field's end.
  const fieldText = createMemo(() => searchTextOf(markdown()));
  const typing = createMemo(() =>
    props.operators ? searchOperatorBeingTyped(fieldText()) : undefined
  );
  const [focused, setFocused] = createSignal(false);
  const personTyped = () => {
    // A value going on past a space is looked up by its own first word, and
    // the words after it are matched against the people found.
    const continued = props.operators
      ? searchPersonValueContinued(fieldText())
      : undefined;
    if (continued) return continued.value;
    const typed = typing();
    if (!typed) return undefined;
    // A plain word may start someone's name, offered as from them or
    // assigned to them; it is looked up only while the field is focused.
    if ('prefix' in typed)
      return focused() ? searchNameBeingTyped(fieldText()) : undefined;
    const names = ['assignee', 'author', 'from'];
    return names.includes(typed.name) ? typed.value : undefined;
  };
  const operatorValues = untrack(() => {
    if (!props.operators) return undefined;
    // A scoped field offers people only, so it reads nothing else.
    return props.scope
      ? createSearchPeopleValues(personTyped, props.people)
      : createSearchOperatorValues(personTyped);
  });
  // Each edit of the field is a new object, so what the keyboard did to the
  // rows before an edit (a row picked out, the rows closed) no longer counts,
  // even when the edit brings the same text back, as in Mail's field.
  const fieldEdit = createMemo((): FieldEdit => ({ text: fieldText() }));
  // The edit whose rows were closed, and whether by leaving them (an arrow
  // past them) rather than Escape: rows left come back when focus does.
  const [dismissed, setDismissed] = createSignal<{
    edit: FieldEdit;
    byLeaving: boolean;
  }>();
  const operatorRows = createMemo(() =>
    operatorValues && focused() && dismissed()?.edit !== fieldEdit()
      ? searchOperatorCompletions(
          fieldText(),
          operatorValues(),
          props.scope,
          !!props.onBind
        )
      : []
  );
  // Rows open on a token with none highlighted.
  const [activeRow, setActiveRow] = createSignal<ActiveRow>(NO_ACTIVE_ROW);
  const activeIndex = () =>
    activeRow().edit === fieldEdit() ? activeRow().index : -1;
  const moveActive = (step: number) => {
    const count = operatorRows().length;
    const next = Math.max(-1, Math.min(count - 1, activeIndex() + step));
    setActiveRow({ edit: fieldEdit(), index: next });
  };
  // Focus arriving or leaving starts the rows over too.
  const setFieldFocused = (next: boolean) => {
    if (next === focused()) return;
    setActiveRow(NO_ACTIVE_ROW);
    setFocused(next);
  };
  const listId = createUniqueId();
  const publish = (value: string) => {
    setMarkdown(value);
    props.onMarkdownChange?.(value);
    if (editor.controls.isInlineMenuOpen()) return;
    const text = searchTextOf(value).trim();
    acknowledgedQuery = text;
    if (text !== props.value) props.onChange(text);
  };
  createEffect(
    on(
      () => props.value,
      (value) => {
        const query = searchTextOf(value).trim();
        if (query === acknowledgedQuery) return;
        acknowledgedQuery = query;
        // Written from outside, the field holds no pills a host should keep.
        setMarkdown(queryMarkdown(value));
        props.onMarkdownChange?.(queryMarkdown(value));
      }
    )
  );
  const editor = buildConfig('chat')
    .namespace('soup-search-bar')
    .singleLine()
    .withMentions({
      sources: ['users'],
      disableMentionTracking: true,
      // `@example.com` searches for the address instead of naming someone.
      keepsAsText: typesAnAddress,
    })
    // A search offers people, not snippets: `;` types a semicolon.
    .withoutSnippets()
    .withHistory({ timeGap: 400 })
    .onChange(publish)
    .onEnter((event) => {
      if (editor.controls.isInlineMenuOpen()) return false;
      if (props.keys) {
        props.keys.enter(event);
        return true;
      }
      if (props.onSubmit && (event.metaKey || event.ctrlKey)) {
        if (event.isComposing) return false;
        props.onSubmit();
        return true;
      }
      editor.controls.blur();
      return true;
    })
    .onEscape(() => {
      if (props.keys) {
        props.keys.escape();
        return true;
      }
      editor.controls.blur();
      props.onDismiss?.();
      props.leaveToResults?.();
      return true;
    })
    .onTab(() => false)
    // The field holds a plain query: formatting pasted or dropped from a
    // document, or set with Cmd/Ctrl+B, would reach the search as Markdown.
    // A paste goes in as its plain text, on one line, where the cursor is.
    .use((lex) =>
      lex.registerCommand(
        PASTE_COMMAND,
        (event) => {
          event.preventDefault();
          if (event instanceof ClipboardEvent) {
            $insertPlainText(event.clipboardData);
          } else if (event instanceof InputEvent) {
            $insertPlainText(event.dataTransfer);
          }
          return true;
        },
        COMMAND_PRIORITY_CRITICAL
      )
    )
    // A drop is placed by the editor, which moves the selection to where it
    // lands (and takes a range moved within the field away) first. A drop
    // from outside an editor goes in there as its plain text, or the link it
    // carries, on one line; one from an editor, or with only formatted text,
    // goes in as the words of the nodes the editor would insert.
    .use((lex) =>
      lex.registerCommand(
        CONTROLLED_TEXT_INSERTION_COMMAND,
        (input) => {
          if (typeof input === 'string' || !input.dataTransfer) return false;
          const data = input.dataTransfer;
          if (data.types.includes('application/x-lexical-editor')) return false;
          if (!data.getData('text/plain') && !data.getData('text/uri-list'))
            return false;
          $insertPlainText(input.dataTransfer);
          return true;
        },
        COMMAND_PRIORITY_CRITICAL
      )
    )
    .use((lex) =>
      lex.registerCommand(
        SELECTION_INSERT_CLIPBOARD_NODES_COMMAND,
        ({ nodes, selection }) => {
          if (!$isRangeSelection(selection)) return false;
          const text = $plainWordsOf(nodes);
          if (text) selection.insertText(text);
          return true;
        },
        COMMAND_PRIORITY_CRITICAL
      )
    )
    .use((lex) =>
      lex.registerCommand(
        FORMAT_TEXT_COMMAND,
        () => true,
        COMMAND_PRIORITY_CRITICAL
      )
    )
    .use((lex) =>
      untrack(() => props.operators)
        ? searchOperatorHighlights(
            () => props.bindings ?? [],
            () => props.scope,
            () => props.knownNames
          )(lex)
        : () => {}
    )
    .use((lex) =>
      lex.registerCommand(
        KEY_ENTER_COMMAND,
        (event) => {
          // The editor turns Shift+Enter into a new line before `onEnter`
          // sees it; a host that owns the keys takes it (the previous match).
          if (!props.keys || !event?.shiftKey) return false;
          if (editor.controls.isInlineMenuOpen()) return false;
          event.preventDefault();
          event.stopPropagation();
          props.keys.enter(event);
          return true;
        },
        COMMAND_PRIORITY_CRITICAL
      )
    )
    .use((lex) =>
      lex.registerCommand(
        KEY_ARROW_DOWN_COMMAND,
        (event) => {
          if (editor.controls.isInlineMenuOpen()) return false;
          if (props.keys) {
            event?.preventDefault();
            if (operatorRows().length === 0) props.keys.arrow('down');
            return true;
          }
          // A modifier with it is the field's own key (Shift or Alt extend
          // the selection, Cmd or Ctrl move to the end), as in any field.
          if (
            event?.shiftKey ||
            event?.altKey ||
            event?.metaKey ||
            event?.ctrlKey
          )
            return false;
          // Past the last row the keyboard goes on to the results, as Mail's;
          // with none to land on it stays where it is.
          if (props.focusResults) {
            event?.preventDefault();
            props.focusResults();
            return true;
          }
          lex.getRootElement()?.blur();
          return true;
        },
        COMMAND_PRIORITY_HIGH
      )
    )
    .use((lex) =>
      lex.registerCommand(
        KEY_ARROW_UP_COMMAND,
        (event) => {
          if (!props.keys || operatorRows().length > 0) return false;
          if (editor.controls.isInlineMenuOpen()) return false;
          event?.preventDefault();
          props.keys.arrow('up');
          return true;
        },
        COMMAND_PRIORITY_HIGH
      )
    );
  const pickOperator = (row: SearchOperatorCompletion) => {
    if (row.kind === 'channel' && row.channel.detail) {
      props.onBind?.({ token: row.insert, channelIds: [row.channel.id] });
    }
    const typed =
      'replaces' in row && row.replaces
        ? row.replaces
        : (searchTokenAtEnd(fieldText()) ?? '');
    editor.controls.getLexical().update(() => {
      $getRoot().selectEnd();
      const selection = $getSelection();
      if (!$isRangeSelection(selection)) return;
      // The typed token ends the field's last text, so it is replaced as one
      // range there: deleting it a character at a time miscounts a cluster
      // such as an emoji with its skin tone.
      const node = selection.anchor.getNode();
      const end = selection.anchor.offset;
      if (
        $isTextNode(node) &&
        node.getTextContent().slice(0, end).endsWith(typed)
      ) {
        selection.setTextNodeRange(node, end - typed.length, node, end);
      } else {
        // Across text nodes, it is deleted one cluster at a time.
        const clusters = [...new Intl.Segmenter().segment(typed)].length;
        for (let index = 0; index < clusters; index++) {
          selection.deleteCharacter(true);
        }
      }
      // A whole operator is followed by a space, so the next word starts, as
      // in Mail's field; an operator's name waits for its value.
      selection.insertText(row.kind === 'name' ? row.insert : `${row.insert} `);
    });
  };
  const dismissRows = (byLeaving = false) => {
    setDismissed({ edit: fieldEdit(), byLeaving });
    setActiveRow(NO_ACTIVE_ROW);
  };
  // The row Enter and Tab take: the highlighted one, or the first while an
  // operator is still being typed. A plain word, or an operator typed whole,
  // is a search already, so Enter runs it and Tab moves on.
  const rowToTake = () => {
    const rows = operatorRows();
    const highlighted = rows[activeIndex()];
    if (highlighted) return highlighted;
    // A person's name going on past a space is that operator's value.
    if (rows[0]?.kind === 'person' && rows[0].replaces) return rows[0];
    const typed = typing();
    if (!typed || 'prefix' in typed || !operatorValues) return undefined;
    if (searchOperatorTypedWhole(fieldText(), operatorValues())) {
      return undefined;
    }
    return rows[0];
  };
  // ArrowDown past the last row goes on to the results, so they close. A
  // host that owns the arrows (find in a channel) keeps the keyboard in the
  // field, and the rows with it.
  const leaveRows = () => {
    if (!props.keys) dismissRows(true);
    return false;
  };
  /** Does what `event` does to the open rows; false when they don't take it. */
  const takeRowKey = (event: KeyboardEvent) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return false;
    }
    const rows = operatorRows();
    const active = activeIndex();
    switch (event.key) {
      case 'ArrowDown':
        if (active < rows.length - 1) {
          moveActive(1);
          return true;
        }
        if (!props.focusResults) return leaveRows();
        // The results take it when there are any; with none, the rows stay.
        if (props.focusResults()) dismissRows(true);
        return true;
      case 'ArrowUp':
        // From the field it goes round to the last row, as Command K's list
        // does, so the cursor never jumps to the field's start.
        if (active < 0) {
          setActiveRow({ edit: fieldEdit(), index: rows.length - 1 });
        } else {
          moveActive(-1);
        }
        return true;
      case 'Enter': {
        const row = rowToTake();
        if (!row) return false;
        pickOperator(row);
        return true;
      }
      case 'Tab': {
        const row = rowToTake();
        if (!row) {
          dismissRows(true);
          return false;
        }
        pickOperator(row);
        return true;
      }
      case 'Escape':
        dismissRows();
        return true;
      default:
        return false;
    }
  };
  const hasContent = () => !!markdown().trim();
  const clearField = () => {
    setMarkdown('');
    props.onMarkdownChange?.('');
    acknowledgedQuery = '';
    props.onChange('');
  };
  const inline = () => props.variant === 'inline';
  // Rows stay inside whatever holds them: the field (Command K's scrolling
  // body) or, listed in the page, the split. When that clips what overflows
  // it, rows past its edge would be hidden, so the rows take the room left
  // below them and scroll.
  const [room, setRoom] = createSignal<number>();
  const suggestions = (listed = false) => (
    <SearchOperatorSuggestions
      rows={operatorRows()}
      active={activeIndex()}
      listId={listId}
      inline={listed}
      maxHeight={room()}
      onPick={(index) => {
        const row = operatorRows()[index];
        if (row) pickOperator(row);
      }}
    />
  );
  let wrapper: HTMLDivElement | undefined;
  let listedFrame: HTMLDivElement | undefined;
  createEffect(() => {
    if (operatorRows().length === 0) return;
    const listed = !!props.suggestionsHost?.();
    const anchor = listed ? listedFrame : wrapper;
    if (!anchor) return;
    const measure = () =>
      setRoom(listed ? roomListed(anchor) : roomBelow(anchor));
    measure();
    window.addEventListener('resize', measure);
    // A split that gets shorter with the rows open, as the bottom panel
    // opening does, moves where they are cut off without a window resize.
    const box = clippingBox(anchor);
    const resized = box ? new ResizeObserver(measure) : undefined;
    if (box) resized?.observe(box);
    onCleanup(() => {
      window.removeEventListener('resize', measure);
      resized?.disconnect();
    });
  });
  // Open rows take their keys before the browser moves the cursor and before
  // the surface around the field: global Search's results and its Escape are
  // hotkeys, which read keys on the document as they go down, so the rows
  // read them on the window, ahead of it.
  const rowsOpen = createMemo(() => operatorRows().length > 0);
  createEffect(
    on(rowsOpen, (open) => {
      if (!open) return;
      const onKeyDown = (event: KeyboardEvent) => {
        const target = event.target;
        if (!(target instanceof Node) || !wrapper?.contains(target)) return;
        if (event.isComposing || event.keyCode === 229) return;
        if (editor.controls.isInlineMenuOpen()) return;
        if (!takeRowKey(event)) return;
        event.preventDefault();
        event.stopPropagation();
      };
      window.addEventListener('keydown', onKeyDown, { capture: true });
      onCleanup(() =>
        window.removeEventListener('keydown', onKeyDown, { capture: true })
      );
    })
  );
  // Rows listed in the page close as focus leaves the field, and a press in
  // the results takes the focus as its button goes down (a tap's as the
  // finger lifts): the results would move up under the pointer and the click
  // land on whatever took their place. A press that leaves the field keeps
  // them until its click is over.
  let pressing = false;
  createEffect(
    on([rowsOpen, () => props.suggestionsHost?.()], ([open, host]) => {
      if (!open || !host) return;
      const start = () => {
        pressing = true;
      };
      const end = () => {
        pressing = false;
      };
      for (const type of PRESS_STARTS) {
        window.addEventListener(type, start, { capture: true });
      }
      for (const type of PRESS_ENDS) {
        window.addEventListener(type, end, { capture: true });
      }
      onCleanup(() => {
        pressing = false;
        for (const type of PRESS_STARTS) {
          window.removeEventListener(type, start, { capture: true });
        }
        for (const type of PRESS_ENDS) {
          window.removeEventListener(type, end, { capture: true });
        }
      });
    })
  );
  let cancelLeave: (() => void) | undefined;
  onCleanup(() => cancelLeave?.());
  const leaveAfterPress = () => {
    cancelLeave?.();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const stopListening = () => {
      for (const type of PRESS_ENDS) {
        window.removeEventListener(type, end, { capture: true });
      }
    };
    const end = () => {
      stopListening();
      // The click comes after the press ends, in the same task.
      timer = setTimeout(() => {
        cancelLeave = undefined;
        if (!wrapper?.contains(document.activeElement)) {
          setFieldFocused(false);
        }
      });
    };
    for (const type of PRESS_ENDS) {
      window.addEventListener(type, end, { capture: true });
    }
    cancelLeave = () => {
      stopListening();
      clearTimeout(timer);
      cancelLeave = undefined;
    };
  };
  createEffect(
    on(
      () => editor.controls.isInlineMenuOpen(),
      (open, wasOpen) => {
        props.onPauseChange?.(open);
        if (wasOpen && !open) untrack(() => publish(markdown()));
      }
    )
  );
  const clearCommand = untrack(() => props.clearCommand);
  const leaveToResults = untrack(() => props.leaveToResults);
  let attachFieldScope: ((element: Element) => void) | undefined;
  let fieldScopeId: string | undefined;
  if (clearCommand || leaveToResults) {
    const [attach, scopeId] = useHotkeyDOMScope('search-field');
    attachFieldScope = attach;
    fieldScopeId = scopeId;
  }
  if (clearCommand && fieldScopeId) {
    registerHotkey({
      hotkey: clearCommand.hotkey,
      scopeId: fieldScopeId,
      hotkeyToken: TOKENS.soup.clearSearch,
      description: () => t('searchResults.clearSearch'),
      runWithInputFocused: true,
      condition: hasContent,
      keyDownHandler: (event) => {
        // Command K runs it without a key. A key clears only from the field:
        // its scope stays active after focus leaves for the page (Enter blurs
        // the field) or for a region that keeps the scope (the sidebar rail).
        // The whole field goes, wherever the cursor is, as one step Cmd+Z
        // brings back; the people menu keeps its keys.
        if (event) {
          if (event.isComposing || event.keyCode === 229) return false;
          if (!wrapper?.contains(document.activeElement)) return false;
          if (editor.controls.isInlineMenuOpen()) return false;
        }
        clearField();
        editor.controls.getLexical().getRootElement()?.focus();
        return true;
      },
    });
  }
  // The editor leaves for the results on its own Escape; the clear button,
  // which Tab reaches, does the same.
  if (leaveToResults && fieldScopeId) {
    registerHotkey({
      hotkey: 'escape',
      scopeId: fieldScopeId,
      description: () => t('searchResults.goToResults'),
      hide: true,
      keyDownHandler: () => {
        const focused = document.activeElement;
        if (!focused || !wrapper?.contains(focused)) return false;
        if (focused === editor.controls.getLexical().getRootElement())
          return false;
        leaveToResults();
        return true;
      },
    });
  }
  return (
    <div
      ref={(element) => {
        wrapper = element;
        attachFieldScope?.(element);
      }}
      class={cn(
        'min-w-0',
        inline()
          ? 'flex-1'
          : 'relative w-full items-center shrink-0 grow mobile:-order-2'
      )}
      data-search-bar-wrapper
      data-no-focus-restore
      onFocusIn={() => {
        // Focus coming back from outside offers the rows the keyboard left
        // again. Rows closed with Escape stay closed: a dialog hands focus
        // back to the field after its own keys move it.
        if (!focused() && dismissed()?.byLeaving) setDismissed(undefined);
        setFieldFocused(true);
      }}
      onFocusOut={(event) => {
        const next = event.relatedTarget as Node | null;
        if (next && event.currentTarget.contains(next)) return;
        if (pressing) leaveAfterPress();
        else setFieldFocused(false);
        if (hasContent() || !props.onDismiss) return;
        props.onDismiss();
      }}
    >
      <div
        class={cn(
          'group w-full relative flex items-center text-sm',
          inline()
            ? 'px-1'
            : 'gap-1.5 rounded-full h-8 mobile:h-9 px-3 mobile:min-w-35 border border-edge-button bg-control not-touch:elevated focus-within:ring-2 focus-within:ring-edge-muted',
          variantStyles[props.variant ?? 'secondary']
        )}
      >
        <Show when={!inline()}>
          <SearchIcon class="size-4 shrink-0" />
        </Show>
        <div
          data-soup-search
          class="flex-1 min-w-0 whitespace-pre overflow-hidden **:[[contenteditable]]:outline-none **:[[contenteditable]]:p-0 **:[[contenteditable]]:whitespace-pre **:[[contenteditable]]:min-h-lh [&_p]:my-0 [&_p]:whitespace-pre"
        >
          <MarkdownShell
            config={editor}
            placeholder={props.placeholder ?? 'Search'}
            autofocus={props.autoFocus}
            value={markdown()}
            class="min-h-0! overflow-visible!"
            ariaLabel={props.label ?? 'Search'}
            // Operators aren't words: a field that reads them checks no
            // spelling, so `type:` and an address aren't marked misspelled.
            spellcheck={props.operators ? false : undefined}
            onConnect={() => {
              props.onConnect?.(editor.controls);
            }}
          />
        </div>
        <Show
          when={
            !inline() && !hasContent() && !props.onDismiss && props.shortcut
          }
        >
          <div class="shrink-0 text-xxs text-ink-extra-muted rounded-sm border border-ink/5 px-1.5 py-px group-focus-within:hidden">
            <Hotkey shortcut={props.shortcut} class="flex gap-1" />
          </div>
        </Show>
        <Show when={!inline() && (hasContent() || props.onDismiss)}>
          <Tooltip.Root placement="bottom">
            <Tooltip.Trigger
              as="button"
              type="button"
              aria-label={t('searchResults.clearSearch')}
              // Enter on it clears, rather than opening the Search view's
              // highlighted result.
              data-owns-enter
              class="ml-auto size-4 mobile:size-6 shrink-0 hover:opacity-60"
              // A press keeps focus where it is, and the click (by mouse or
              // keyboard) clears the field and puts the cursor in it.
              onMouseDown={(event: MouseEvent) => {
                event.preventDefault();
                event.stopPropagation();
              }}
              onClick={() => {
                clearField();
                // The editor's own focus moves only its selection, and an
                // emptied field has none, so the field itself takes focus.
                if (props.onDismiss) props.onDismiss();
                else editor.controls.getLexical().getRootElement()?.focus();
              }}
            >
              <XIcon class="size-4 mobile:size-6" />
            </Tooltip.Trigger>
            <Tooltip.Portal>
              <Tooltip.Content>
                <Show when={clearCommand?.hotkey} fallback={t('common.clear')}>
                  <div class="flex items-center gap-2">
                    <div class="text-xs">{t('common.clear')}</div>
                    <div class="ml-auto flex items-center gap-1">
                      <Hotkey token={TOKENS.soup.clearSearch} theme="subtle" />
                    </div>
                  </div>
                </Show>
              </Tooltip.Content>
            </Tooltip.Portal>
          </Tooltip.Root>
        </Show>
      </div>
      <Show when={operatorRows().length > 0}>
        <Show
          when={props.suggestionsHost?.()}
          fallback={
            <div
              class={cn(
                'absolute top-full left-0 z-item-options-menu w-full',
                inline() ? 'mt-2' : 'mt-1'
              )}
            >
              {suggestions()}
            </div>
          }
        >
          {(host) => (
            <Portal mount={host()}>
              <div
                ref={listedFrame}
                class="border-b border-edge-muted py-1 pr-1 pl-7"
              >
                {suggestions(true)}
              </div>
            </Portal>
          )}
        </Show>
      </Show>
    </div>
  );
}
