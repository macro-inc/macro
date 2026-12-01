import { render, screen, waitFor } from '@solidjs/testing-library';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  getNearestEditorFromDOMNode,
  KEY_ARROW_DOWN_COMMAND,
  KEY_ARROW_UP_COMMAND,
  KEY_ENTER_COMMAND,
  KEY_ESCAPE_COMMAND,
  type LexicalEditor,
} from 'lexical';
import { createSignal } from 'solid-js';
import { expect, it, onTestFinished, vi } from 'vitest';
import { SearchbarInput } from './soup-view-search-bar';

// The editor's popup menus need app providers; these keys never open them.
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

const press = (
  editor: LexicalEditor,
  command: typeof KEY_ENTER_COMMAND,
  init: KeyboardEventInit
) => editor.dispatchCommand(command, new KeyboardEvent('keydown', init));

// Find in a channel owns Enter, Shift+Enter, Escape and the arrows; the
// editor must hand them over rather than act on them itself.
it('hands a host the keys no suggestion row takes', async () => {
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
  const [value, setValue] = createSignal('');
  const keys = { enter: vi.fn(), escape: vi.fn(), arrow: vi.fn() };
  render(() => (
    <SearchbarInput
      variant="inline"
      label="Find"
      keys={keys}
      value={value()}
      onChange={setValue}
    />
  ));
  const root = await screen.findByRole('textbox', { name: 'Find' });
  const editor = await waitFor(() => {
    const connected = getNearestEditorFromDOMNode(root);
    if (!connected) throw new Error('editor not connected');
    return connected;
  });
  editor.update(
    () => {
      const paragraph = $createParagraphNode();
      const text = $createTextNode('from:me budget');
      paragraph.append(text);
      $getRoot().clear().append(paragraph);
      text.select();
    },
    { discrete: true }
  );
  await waitFor(() => expect(value()).toBe('from:me budget'));
  root.focus();

  press(editor, KEY_ENTER_COMMAND, { key: 'Enter' });
  expect(keys.enter).toHaveBeenLastCalledWith(
    expect.objectContaining({ shiftKey: false })
  );

  press(editor, KEY_ENTER_COMMAND, { key: 'Enter', shiftKey: true });
  expect(keys.enter).toHaveBeenCalledTimes(2);
  expect(keys.enter).toHaveBeenLastCalledWith(
    expect.objectContaining({ shiftKey: true })
  );
  // Shift+Enter is the previous match, never a new line in the query.
  expect(editor.getEditorState().read(() => $getRoot().getTextContent())).toBe(
    'from:me budget'
  );

  press(editor, KEY_ARROW_DOWN_COMMAND, { key: 'ArrowDown' });
  press(editor, KEY_ARROW_UP_COMMAND, { key: 'ArrowUp' });
  expect(keys.arrow.mock.calls).toEqual([['down'], ['up']]);

  press(editor, KEY_ESCAPE_COMMAND, { key: 'Escape' });
  expect(keys.escape).toHaveBeenCalledTimes(1);
});
