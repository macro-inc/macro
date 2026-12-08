import { moveSuggestionHighlight } from '@app/components/view-shell/list-search-keys';
import { SearchOperatorOverlay } from '@app/components/view-shell/search-operator-text';
import { SearchTipsSheet } from '@app/components/view-shell/search-tips';
import { EMAIL_SEARCH_DOCS_URL } from '@app/constants/docs-links';
import { t } from '@app/lib/i18n';
import {
  MobileListSearchField,
  useMobileListSearchEscape,
} from '@components/app/mobile/MobileListSearchField';
import InfoIcon from '@icon/system/regular/info.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, CommandMenuSearchInput } from '@ui';
import { createSignal, Show, untrack } from 'solid-js';
import { EmailSearchSuggestionList } from '../../components/EmailSearchSuggestionList';
import { emailSearchTips } from '../../components/EmailSearchTips';
import type { EmailSearchSuggestions } from '../../search/create-email-search-suggestions';
import { emailSearchTextParts } from '../../search/email-search-scope';

/**
 * The field and Cancel of Email's search page on touch, in place of the list
 * pane's pill row, so on wide touch it stays above the list beside a thread.
 * The list below shows the results as you type.
 */
export function EmailMobileSearchField(props: {
  search: string;
  setSearch: (search: string) => void;
  suggestions: EmailSearchSuggestions;
  /** Clears the search and returns to the mailbox. */
  onCancel: () => void;
  /** Returns to the mailbox, keeping the search for the next opening. */
  onLeave: () => void;
  /** The page opened on a kept search: focusing it first selects it. */
  restored?: boolean;
  ref: (input: HTMLInputElement) => void;
}) {
  let input: HTMLInputElement | undefined;
  const [tipsOpen, setTipsOpen] = createSignal(false);
  let selectOnFocus = untrack(() => props.restored ?? false);

  useMobileListSearchEscape({ input: () => input, onLeave: props.onLeave });

  // Keeps the keyboard up for presses on the field's own controls.
  const keepFocus = (event: Event) => event.preventDefault();
  // A hardware keyboard walks the rows under the field and picks one; a
  // picked view or operator keeps the keyboard up for the words, as a tap
  // does.
  const moveInSuggestions = (event: KeyboardEvent) => {
    const suggestions = props.suggestions;
    if (moveSuggestionHighlight(suggestions, event)) return true;

    const active = suggestions.active();
    if (event.key !== 'Enter' || active < 0) return false;

    const editsQuery = suggestions.editsQuery?.(active) ?? false;
    suggestions.pick(active);
    if (!editsQuery) input?.blur();
    return true;
  };

  return (
    <>
      <MobileListSearchField
        onCancel={props.onCancel}
        trailing={
          <Show
            when={props.search}
            fallback={
              <Button
                aria-label={t('searchOperators.tips')}
                variant="ghost"
                size="icon-sm"
                onClick={() => setTipsOpen(true)}
              >
                <InfoIcon class="size-4" />
              </Button>
            }
          >
            <Button
              aria-label={t('emailViews.clearSearch')}
              variant="ghost"
              size="icon-sm"
              onPointerDown={keepFocus}
              onMouseDown={keepFocus}
              onClick={() => props.setSearch('')}
            >
              <XIcon class="size-4" />
            </Button>
          </Show>
        }
      >
        {/* Operators (`in:sent`) are drawn as tokens behind the text. */}
        <div class="relative flex min-w-0 flex-1">
          <SearchOperatorOverlay
            parts={emailSearchTextParts(props.search)}
            input={() => input}
            class="text-base text-ink"
          />
          <CommandMenuSearchInput
            ref={(element: HTMLInputElement) => {
              input = element;
              props.ref(element);
            }}
            type="search"
            enterkeyhint="search"
            autocomplete="off"
            aria-label={t('emailViews.searchEmail')}
            aria-controls={props.suggestions.listId}
            aria-activedescendant={props.suggestions.activeId?.()}
            placeholder={t('emailViews.searchAllMail')}
            class="text-base text-transparent caret-ink [&::-webkit-search-cancel-button]:hidden"
            value={props.search}
            onInput={(event) => props.setSearch(event.currentTarget.value)}
            onFocus={(event) => {
              props.suggestions.setFocused(true);
              if (!selectOnFocus) return;

              selectOnFocus = false;
              event.currentTarget.select();
            }}
            onBlur={() => props.suggestions.setFocused(false)}
            onKeyDown={(event) => {
              if (isComposing(event)) return;
              if (moveInSuggestions(event)) {
                event.preventDefault();
                return;
              }
              // Search drops the keyboard to show the results.
              if (event.key !== 'Enter') return;
              props.suggestions.commit();
              input?.blur();
            }}
          />
        </div>
      </MobileListSearchField>
      <SearchTipsSheet
        tips={emailSearchTips()}
        docsUrl={EMAIL_SEARCH_DOCS_URL}
        open={tipsOpen()}
        onOpenChange={setTipsOpen}
      />
    </>
  );
}

/**
 * The views an `in:` being typed can name, the operators that finish what is
 * typed, or recent searches, below the search field while it has focus.
 */
export function EmailMobileSearchSuggestions(props: {
  suggestions: EmailSearchSuggestions;
  /** Drops the keyboard to show the picked search's results. */
  onPicked: () => void;
}) {
  return (
    <Show when={props.suggestions.listed().length > 0}>
      <div class="shrink-0 pt-(--mobile-content-inset-top)">
        <EmailSearchSuggestionList
          suggestions={props.suggestions}
          onPick={(index) => {
            const editsQuery = props.suggestions.editsQuery?.(index) ?? false;
            props.suggestions.pick(index);
            // A view or operator picked keeps the keyboard up to type the words.
            if (!editsQuery) props.onPicked();
          }}
        />
      </div>
    </Show>
  );
}

// Safari reports the Enter that commits a composition as not composing; its
// key code still marks it.
function isComposing(event: KeyboardEvent) {
  return event.isComposing || event.keyCode === 229;
}
