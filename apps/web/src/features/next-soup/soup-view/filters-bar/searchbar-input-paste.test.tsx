import { render, screen, waitFor } from '@solidjs/testing-library';
import {
  $createParagraphNode,
  $createRangeSelection,
  $createTextNode,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $isTextNode,
  CONTROLLED_TEXT_INSERTION_COMMAND,
  getNearestEditorFromDOMNode,
  type LexicalEditor,
  type LexicalNode,
  SELECTION_INSERT_CLIPBOARD_NODES_COMMAND,
} from 'lexical';
import { createSignal } from 'solid-js';
import { expect, it, onTestFinished, vi } from 'vitest';
import { SearchbarInput } from './soup-view-search-bar';

// The editor's popup menus need app providers; pasting never opens them.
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

/** A paste as a browser delivers it, with the clipboard's text and HTML. */
class TestClipboardEvent extends Event {
  clipboardData: DataTransfer;
  constructor(text: string, html = '') {
    super('paste', { bubbles: true, cancelable: true });
    const data: Record<string, string> = {
      'text/plain': text,
      'text/html': html,
    };
    this.clipboardData = {
      getData: (type: string) => data[type] ?? '',
      types: Object.keys(data).filter((type) => data[type]),
      files: [],
      items: [],
    } as unknown as DataTransfer;
  }
}

/** Mounts the Search field, empty and focused; returns its editor and query. */
async function mountField() {
  vi.stubGlobal('ClipboardEvent', TestClipboardEvent);
  // The editor's rich-text paste reads drag events too, which jsdom lacks.
  vi.stubGlobal('DragEvent', class DragEvent extends Event {});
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
  render(() => (
    <SearchbarInput label="Search" value={value()} onChange={setValue} />
  ));
  const root = await screen.findByRole('textbox', { name: 'Search' });
  const editor = await waitFor(() => {
    const connected = getNearestEditorFromDOMNode(root);
    if (!connected) throw new Error('editor not connected');
    return connected;
  });
  root.focus();
  editor.update(() => $getRoot().selectEnd(), { discrete: true });
  return { root, editor, value };
}

const typeText = (editor: LexicalEditor, text: string) =>
  editor.update(
    () => {
      const selection = $getSelection();
      if ($isRangeSelection(selection)) selection.insertText(text);
    },
    { discrete: true }
  );

it('pastes formatted text as plain text and searches for it as typed', async () => {
  const { root, editor, value } = await mountField();

  root.dispatchEvent(
    new TestClipboardEvent('frogs zzqx', '<h2><b>frogs zzqx</b></h2>')
  );
  await waitFor(() => expect(value()).toBe('frogs zzqx'));

  // What is typed after it is plain too.
  typeText(editor, ' birds');
  await waitFor(() => expect(value()).toBe('frogs zzqx birds'));
});

it('pastes several lines as one line of words', async () => {
  const { root, value } = await mountField();

  root.dispatchEvent(new TestClipboardEvent('type:folder\nbirds'));
  await waitFor(() => expect(value()).toBe('type:folder birds'));
});

it('keeps bold out of the field', async () => {
  const { root, editor, value } = await mountField();

  root.dispatchEvent(
    new KeyboardEvent('keydown', {
      key: 'b',
      code: 'KeyB',
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    })
  );
  typeText(editor, 'budget');
  await waitFor(() => expect(value()).toBe('budget'));
});

// A drop is placed by the editor, which hands the field the nodes to insert
// where it was dropped (a move within the field included); they go in as
// their words.
it('inserts dropped formatted nodes as plain words where they land', async () => {
  const { editor, value } = await mountField();
  typeText(editor, 'red green');
  await waitFor(() => expect(value()).toBe('red green'));

  editor.update(
    () => {
      const text = $getRoot().getFirstDescendant();
      if (!$isTextNode(text)) throw new Error('no text in the field');
      const dropPoint = $createRangeSelection();
      dropPoint.anchor.set(text.getKey(), 0, 'text');
      dropPoint.focus.set(text.getKey(), 0, 'text');
      editor.dispatchCommand(SELECTION_INSERT_CLIPBOARD_NODES_COMMAND, {
        nodes: [$createTextNode('blue ').toggleFormat('bold')],
        selection: dropPoint,
      });
    },
    { discrete: true }
  );
  await waitFor(() => expect(value()).toBe('blue red green'));
});

it('keeps inline words together and blocks apart', async () => {
  const { editor, value } = await mountField();
  const insert = (nodes: () => LexicalNode[]) =>
    editor.update(
      () => {
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) return;
        editor.dispatchCommand(SELECTION_INSERT_CLIPBOARD_NODES_COMMAND, {
          nodes: nodes(),
          selection,
        });
      },
      { discrete: true }
    );

  insert(() => [
    $createTextNode('bud').toggleFormat('bold'),
    $createTextNode('get'),
  ]);
  await waitFor(() => expect(value()).toBe('budget'));
  insert(() => [
    $createParagraphNode().append($createTextNode(' frogs')),
    $createParagraphNode().append($createTextNode('zzqx')),
  ]);
  await waitFor(() => expect(value()).toBe('budget frogs zzqx'));
});

// A drop of plain text alone reaches the field as the browser's own drop,
// placed where it lands; its lines go in as one.
it('drops plain text on one line where it lands', async () => {
  const { editor, value } = await mountField();
  const drop = Object.assign(new Event('beforeinput'), {
    inputType: 'insertFromDrop',
    dataTransfer: {
      types: ['text/plain'],
      getData: (type: string) => (type === 'text/plain' ? 'red\ngreen' : ''),
    },
  });
  editor.update(
    () => {
      editor.dispatchCommand(
        CONTROLLED_TEXT_INSERTION_COMMAND,
        drop as unknown as InputEvent
      );
    },
    { discrete: true }
  );
  await waitFor(() => expect(value()).toBe('red green'));
});

// A link dragged from a page can carry its address and the page's HTML for it,
// with no plain text: the address is what goes in, not the link's words.
it('drops a link as its address, not its HTML', async () => {
  const { editor, value } = await mountField();
  const data: Record<string, string> = {
    'text/uri-list': 'https://example.com/report',
    'text/html': '<a href="https://example.com/report">Report</a>',
  };
  const drop = Object.assign(new Event('beforeinput'), {
    inputType: 'insertFromDrop',
    dataTransfer: {
      types: Object.keys(data),
      getData: (type: string) => data[type] ?? '',
      files: [],
      items: [],
    },
  });
  editor.update(
    () => {
      editor.dispatchCommand(
        CONTROLLED_TEXT_INSERTION_COMMAND,
        drop as unknown as InputEvent
      );
    },
    { discrete: true }
  );
  await waitFor(() => expect(value()).toBe('https://example.com/report'));
});
