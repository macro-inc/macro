import {
  $createUserMentionNode,
  $isUserMentionNode,
} from '@macro-inc/lexical-core';
import { fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $isElementNode,
  getNearestEditorFromDOMNode,
  type LexicalEditor,
} from 'lexical';
import { type ComponentProps, createSignal } from 'solid-js';
import { expect, it, onTestFinished, vi } from 'vitest';
import { SearchbarInput } from './soup-view-search-bar';

// The editor's popup menus need app providers; these tests open none.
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

type FieldProps = Omit<
  ComponentProps<typeof SearchbarInput>,
  'value' | 'onChange'
>;

/** Mounts the Search field holding `value`; returns its editor and query. */
async function mountField(props: FieldProps, value = '') {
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
    Reflect.deleteProperty(Range.prototype, 'getBoundingClientRect');
  });
  const [query, setQuery] = createSignal(value);
  const mounted = render(() => (
    <SearchbarInput
      label="Search"
      {...props}
      value={query()}
      onChange={setQuery}
    />
  ));
  const root = await screen.findByRole('textbox', { name: 'Search' });
  const editor = await waitFor(() => {
    const connected = getNearestEditorFromDOMNode(root);
    if (!connected) throw new Error('editor not connected');
    return connected;
  });
  return { root, editor, query, unmount: mounted.unmount };
}

const write = (editor: LexicalEditor, build: () => void) =>
  editor.update(
    () => {
      $getRoot().clear();
      build();
    },
    { discrete: true }
  );

it('clears the field with the x and leaves the cursor in it', async () => {
  const { root, editor, query } = await mountField({});
  write(editor, () => {
    $getRoot().append($createParagraphNode().append($createTextNode('birds')));
  });
  await waitFor(() => expect(query()).toBe('birds'));
  // The cursor is elsewhere, as after Escape.
  const outside = document.createElement('button');
  document.body.append(outside);
  onTestFinished(() => outside.remove());
  outside.focus();

  const clear = screen.getByRole('button', { name: 'Clear search' });
  fireEvent.mouseDown(clear);
  fireEvent.click(clear);
  await waitFor(() => expect(query()).toBe(''));
  await waitFor(() => expect(document.activeElement).toBe(root));
});

it('opens again with its @mention pills, as it was kept', async () => {
  const kept = vi.fn<(markdown: string) => void>();
  const first = await mountField({ onMarkdownChange: kept });
  write(first.editor, () => {
    $getRoot().append(
      $createParagraphNode().append(
        $createUserMentionNode({
          userId: 'macro|ana@example.com',
          email: 'ana@example.com',
          displayName: 'Ana',
        }),
        $createTextNode(' budget')
      )
    );
  });
  await waitFor(() => expect(first.query()).toBe('ana@example.com budget'));
  const markdown = kept.mock.calls.at(-1)?.[0] ?? '';
  first.unmount();

  const second = await mountField(
    { initialValue: 'ana@example.com budget', initialMarkdown: markdown },
    'ana@example.com budget'
  );
  const mentions = second.editor.getEditorState().read(
    () =>
      $getRoot()
        .getChildren()
        .flatMap((block) => ($isElementNode(block) ? block.getChildren() : []))
        .filter($isUserMentionNode).length
  );
  expect(mentions).toBe(1);
  expect(second.root.textContent).not.toContain('ana@example.com');
});

it('opens as the kept query when its markup no longer reads as it', async () => {
  const { root } = await mountField(
    { initialValue: 'forecast', initialMarkdown: 'budget' },
    'forecast'
  );
  expect(root.textContent).toBe('forecast');
});
