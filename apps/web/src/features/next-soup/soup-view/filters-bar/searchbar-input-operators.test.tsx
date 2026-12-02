import { render, screen, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { expect, it, onTestFinished, vi } from 'vitest';
import { SearchbarInput } from './soup-view-search-bar';

// The editor's popup menus need app providers; typing an operator never
// opens them.
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn() }),
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/ActionsMenu', () => ({
  ActionMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/EmojiMenu', () => ({
  EmojiMenu: () => null,
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/FloatingFormatMenu',
  () => ({ FloatingFormatMenu: () => null })
);
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/FloatingGifMenu',
  () => ({ FloatingGifMenu: () => null })
);
vi.mock(
  '@core/component/LexicalMarkdown/component/menu/FloatingLinkMenu',
  () => ({ FloatingLinkMenu: () => null })
);
vi.mock('@core/component/LexicalMarkdown/component/menu/MentionsMenu', () => ({
  MentionsMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/SkillsMenu', () => ({
  SkillsMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/SnippetsMenu', () => ({
  SnippetsMenu: () => null,
}));
vi.mock('@core/component/LexicalMarkdown/component/menu/TagsMenu', () => ({
  TagsMenu: () => null,
}));
vi.mock('./search-operator-values', () => {
  const none = () => ({ people: [], tags: [], inboxes: [], channels: [] });
  return {
    createSearchOperatorValues: () => none,
    createSearchPeopleValues: () => none,
  };
});

/** The page's CSS highlights, which jsdom doesn't have, by name. */
function stubHighlights() {
  const highlights = new Map<string, unknown>();
  vi.stubGlobal('CSS', { highlights });
  vi.stubGlobal(
    'Highlight',
    class {
      ranges: Range[];
      constructor(...ranges: Range[]) {
        this.ranges = ranges;
      }
    }
  );
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  Object.defineProperty(Range.prototype, 'getBoundingClientRect', {
    configurable: true,
    value: () => new DOMRect(),
  });
  onTestFinished(() => {
    vi.unstubAllGlobals();
    Reflect.deleteProperty(Range.prototype, 'getBoundingClientRect');
  });
  return highlights;
}

async function mountField(operators: boolean) {
  const [value, setValue] = createSignal('');
  render(() => (
    <SearchbarInput
      operators={operators}
      label="Search"
      initialValue="type:task budget"
      value={value()}
      onChange={setValue}
    />
  ));
  const field = await screen.findByRole('textbox', { name: 'Search' });
  await waitFor(() => expect(field.textContent).toBe('type:task budget'));
  field.focus();
  return field;
}

it('draws typed operators in a field that reads them', async () => {
  const highlights = stubHighlights();
  await mountField(true);
  await waitFor(() => expect(highlights.has('search-operator')).toBe(true));
});

// `type:task` and an address aren't misspelled words.
it('checks no spelling in a field that reads operators', async () => {
  stubHighlights();
  const field = await mountField(true);
  expect(field.getAttribute('spellcheck')).toBe('false');
});

// The Search view's field without typed search sends what is typed as words.
it('draws no operators in a field that reads none', async () => {
  const highlights = stubHighlights();
  const field = await mountField(false);
  await new Promise((resolve) => setTimeout(resolve, 50));
  expect(highlights.has('search-operator')).toBe(false);
  expect(screen.queryByRole('listbox')).toBeNull();
  expect(field.getAttribute('spellcheck')).toBeNull();
});
