import { HOTKEY_SCOPE_NEUTRAL_DATA_ATTRIBUTE } from '@core/dom-selectors';
import { getActiveCommandsFromScope } from '@core/hotkey/getCommands';
import { attachGlobalDOMScope, useHotKeyRoot } from '@core/hotkey/hotkeys';
import { activeScope, setActiveScope } from '@core/hotkey/state';
import { TOKENS } from '@core/hotkey/tokens';
import { runCommand } from '@core/hotkey/utils';
import { render, screen, waitFor } from '@solidjs/testing-library';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  getNearestEditorFromDOMNode,
  type LexicalEditor,
  type ParagraphNode,
  type TextNode,
} from 'lexical';
import { type ComponentProps, createSignal, type JSX } from 'solid-js';
import { afterEach, beforeAll, expect, it, onTestFinished, vi } from 'vitest';
import { CHANNEL_FIND_SCOPE } from '../../../channel/Channel/channel-find-query';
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
// A person row's picture reads the app's user data.
vi.mock('@core/component/UserIcon', () => ({ UserIcon: () => null }));
// The operator rows these tests walk.
vi.mock('./search-operator-values', () => {
  const values = () => ({
    people: [
      { email: 'leo@example.com', name: 'Leo Martinez' },
      { email: 'pine@example.com', name: 'Pine Martin' },
    ],
    tags: ['launch', 'launch-plan'],
    inboxes: [],
    ownInboxes: [],
    channels: [
      { id: 'dm', name: 'Macronaught', detail: 'leo@example.com' },
      { id: 'team', name: 'Macronaught', detail: 'Team channel' },
    ],
  });
  return {
    createSearchOperatorValues: () => values,
    createSearchPeopleValues: () => values,
  };
});

/** Presses a key in the focused field, as the browser delivers it. */
const press = (init: KeyboardEventInit) => {
  const event = new KeyboardEvent('keydown', {
    bubbles: true,
    cancelable: true,
    ...init,
  });
  document.activeElement?.dispatchEvent(event);
  return event;
};

const textOf = (editor: LexicalEditor) =>
  editor.getEditorState().read(() => $getRoot().getTextContent());

type FieldProps = Omit<
  ComponentProps<typeof SearchbarInput>,
  'value' | 'onChange'
>;

/**
 * The app's hotkey root around the field, as every split has it, beside a
 * button of the sidebar rail, which keeps the scope focus had.
 */
function HotkeyRoot(props: { children: JSX.Element }) {
  useHotKeyRoot();
  return (
    <div ref={(element) => attachGlobalDOMScope(element)}>
      {props.children}
      <div {...{ [HOTKEY_SCOPE_NEUTRAL_DATA_ATTRIBUTE]: '' }}>
        <button type="button">Create</button>
      </div>
    </div>
  );
}

beforeAll(() => {
  Element.prototype.scrollIntoView = vi.fn();
});

afterEach(() => setActiveScope('global'));

/** Presses and lets go of a key in the focused field, as the hotkeys read it. */
const pressAndRelease = (key: string, init: KeyboardEventInit = {}) => {
  press({ key, ...init });
  document.activeElement?.dispatchEvent(
    new KeyboardEvent('keyup', { key, bubbles: true, cancelable: true })
  );
};

/**
 * Mounts the field focused, holding `text` with the cursor at its end, under
 * the app's hotkey root when `hotkeys` is set.
 */
async function mountField(props: FieldProps, text: string, hotkeys = false) {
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
  const field = () => (
    <SearchbarInput {...props} value={value()} onChange={setValue} />
  );
  render(() => (hotkeys ? <HotkeyRoot>{field()}</HotkeyRoot> : field()));
  const root = await screen.findByRole('textbox', { name: props.label });
  const editor = await waitFor(() => {
    const connected = getNearestEditorFromDOMNode(root);
    if (!connected) throw new Error('editor not connected');
    return connected;
  });
  editor.update(
    () => {
      const paragraph = $createParagraphNode();
      const node = $createTextNode(text);
      paragraph.append(node);
      $getRoot().clear().append(paragraph);
      node.select();
    },
    { discrete: true }
  );
  await waitFor(() => expect(value()).toBe(text));
  root.focus();
  return editor;
}

/** The highlighted suggestion row, or -1. */
const highlighted = () =>
  screen
    .queryAllByRole('option')
    .findIndex((row) => row.getAttribute('aria-selected') === 'true');

// Find in a channel owns Enter, Shift+Enter, Escape and the arrows; the
// editor must hand them over rather than act on them itself.
it('hands a host the keys no suggestion row takes', async () => {
  const keys = { enter: vi.fn(), escape: vi.fn(), arrow: vi.fn() };
  const editor = await mountField(
    { variant: 'inline', label: 'Find', keys },
    'from:me budget'
  );

  press({ key: 'Enter' });
  expect(keys.enter).toHaveBeenLastCalledWith(
    expect.objectContaining({ shiftKey: false })
  );

  press({ key: 'Enter', shiftKey: true });
  expect(keys.enter).toHaveBeenCalledTimes(2);
  expect(keys.enter).toHaveBeenLastCalledWith(
    expect.objectContaining({ shiftKey: true })
  );
  // Shift+Enter is the previous match, never a new line in the query.
  expect(textOf(editor)).toBe('from:me budget');

  press({ key: 'ArrowDown' });
  press({ key: 'ArrowUp' });
  expect(keys.arrow.mock.calls.map(([direction]) => direction)).toEqual([
    'down',
    'up',
  ]);

  press({ key: 'Escape' });
  expect(keys.escape).toHaveBeenCalledTimes(1);
});

// ArrowDown past the field lands on the first result, as Mail's field does;
// with no result to land on, the key stays in the field and the caret with it.
it.each([true, false])(
  'hands ArrowDown to the results, or keeps it with none (a result: %s)',
  async (landed) => {
    const focusResults = vi.fn(() => landed);
    await mountField({ label: 'Search', focusResults }, 'birds');
    const root = screen.getByRole('textbox', { name: 'Search' });

    const event = press({ key: 'ArrowDown' });

    expect(focusResults).toHaveBeenCalledOnce();
    expect(event.defaultPrevented).toBe(true);
    if (!landed) expect(document.activeElement).toBe(root);
  }
);

it('leaves Cmd or Ctrl with ArrowDown to the field', async () => {
  const focusResults = vi.fn(() => true);
  await mountField({ label: 'Search', focusResults }, 'birds');

  press({ key: 'ArrowDown', metaKey: true });
  press({ key: 'ArrowDown', ctrlKey: true });

  expect(focusResults).not.toHaveBeenCalled();
});

it('keeps the suggestions open when ArrowDown past them finds no result', async () => {
  const focusResults = vi.fn(() => false);
  await mountField(
    { operators: true, label: 'Search', focusResults },
    'status:in'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(2));

  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  const past = press({ key: 'ArrowDown' });

  expect(focusResults).toHaveBeenCalledOnce();
  expect(past.defaultPrevented).toBe(true);
  expect(screen.getAllByRole('option').length).toBe(2);
});

// An arrow that moves the highlighted row is the list's: the browser must not
// also move the cursor to the field's end or start.
it('moves the highlighted suggestion and leaves the cursor in the Search field', async () => {
  await mountField({ operators: true, label: 'Search' }, 'type:');
  await waitFor(() =>
    expect(screen.getAllByRole('option').length).toBeGreaterThan(1)
  );

  expect(press({ key: 'ArrowDown' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(0);
  expect(press({ key: 'ArrowDown' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(1);
  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(0);
  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(-1);
});

// With no row highlighted, ArrowUp goes round to the last row, as Command K's
// list does, rather than moving the cursor to the field's start.
it('highlights the last suggestion on ArrowUp with none highlighted', async () => {
  await mountField({ operators: true, label: 'Search' }, 'from:');
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));

  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(2);
  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(1);
  expect(screen.getAllByRole('option')).toHaveLength(3);
});

// As reported: rows closed with Escape and opened again by an edit open with
// none highlighted, and ArrowUp there stays with them.
it('highlights the last suggestion on ArrowUp after Escape and an edit', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'from:'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  press({ key: 'Escape' });
  expect(screen.queryAllByRole('option')).toHaveLength(0);

  // A letter typed, then taken back with Backspace.
  for (const text of ['from:l', 'from:']) {
    editor.update(
      () => {
        const paragraph = $getRoot().getFirstChildOrThrow<ParagraphNode>();
        paragraph.clear();
        const node = $createTextNode(text);
        paragraph.append(node);
        node.select();
      },
      { discrete: true }
    );
  }
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  expect(highlighted()).toBe(-1);

  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(2);
  expect(screen.getAllByRole('option')).toHaveLength(3);
});

it('moves the highlighted suggestion and leaves the cursor in find in a channel', async () => {
  const keys = { enter: vi.fn(), escape: vi.fn(), arrow: vi.fn() };
  await mountField(
    {
      variant: 'inline',
      operators: true,
      scope: CHANNEL_FIND_SCOPE,
      keys,
      label: 'Find',
    },
    'fr'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(1));

  expect(press({ key: 'ArrowDown' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(0);
  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(-1);
  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(highlighted()).toBe(0);
  // The rows took every arrow, so the find bar stepped through no matches.
  expect(keys.arrow).not.toHaveBeenCalled();

  // Once they are closed, the arrows are the find bar's again.
  press({ key: 'Escape' });
  expect(screen.queryAllByRole('option')).toHaveLength(0);
  expect(press({ key: 'ArrowUp' }).defaultPrevented).toBe(true);
  expect(press({ key: 'ArrowDown' }).defaultPrevented).toBe(true);
  expect(keys.arrow.mock.calls.map(([direction]) => direction)).toEqual([
    'up',
    'down',
  ]);
});

// An operator still being typed is no search yet: Enter takes the highlighted
// row, or the first, as the @mention menu does, rather than dropping it.
it('takes the first suggestion on Enter while an operator is typed', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'status:in'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(2));

  expect(press({ key: 'Enter' }).defaultPrevented).toBe(true);
  await waitFor(() => expect(textOf(editor)).toBe('status:in_progress '));
  expect(document.activeElement).toBe(
    screen.getByRole('textbox', { name: 'Search' })
  );
});

it('takes the highlighted suggestion, or the first, on Tab', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'type:'
  );
  await waitFor(() =>
    expect(screen.getAllByRole('option').length).toBeGreaterThan(1)
  );

  expect(press({ key: 'Tab' }).defaultPrevented).toBe(true);
  await waitFor(() => expect(textOf(editor)).toBe('type:task '));

  press({ key: 'End' });
  editor.update(
    () => {
      const node = $createTextNode('priority:');
      $getRoot().getFirstChildOrThrow<ParagraphNode>().append(node);
      node.select();
    },
    { discrete: true }
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(4));
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  press({ key: 'Tab' });
  await waitFor(() => expect(textOf(editor)).toBe('type:task priority:high '));
});

// As in Mail's field, rows open on a token with none highlighted, so Enter
// never takes the person picked last when the same text is typed again.
it('starts the rows unhighlighted when a picked token is typed again', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'from:'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  expect(highlighted()).toBe(2);
  press({ key: 'Enter' });
  await waitFor(() => expect(textOf(editor)).toBe('from:pine@example.com '));

  for (const text of ['', 'f', 'from:']) {
    editor.update(
      () => {
        const paragraph = $getRoot().getFirstChildOrThrow<ParagraphNode>();
        paragraph.clear();
        const node = $createTextNode(text);
        paragraph.append(node);
        node.select();
      },
      { discrete: true }
    );
  }
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  expect(highlighted()).toBe(-1);
  press({ key: 'ArrowDown' });
  expect(highlighted()).toBe(0);
});

it('starts the rows unhighlighted when focus comes back', async () => {
  await mountField({ operators: true, label: 'Search' }, 'from:');
  const field = screen.getByRole('textbox', { name: 'Search' });
  const outside = document.createElement('button');
  document.body.append(outside);
  onTestFinished(() => outside.remove());
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  expect(highlighted()).toBe(2);

  outside.focus();
  expect(screen.queryAllByRole('option')).toHaveLength(0);
  field.focus();
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  expect(highlighted()).toBe(-1);
});

// A plain word, or an operator typed whole, is already a search: Enter runs
// it and Tab moves on, whatever the rows offer beside it.
it('leaves a plain word or a whole operator as typed on Enter and Tab', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'tag:launch'
  );
  await waitFor(() =>
    expect(screen.getByRole('option').textContent).toBe('tag:launch-plan')
  );

  expect(press({ key: 'Tab' }).defaultPrevented).toBe(false);
  expect(screen.queryAllByRole('option')).toHaveLength(0);
  expect(textOf(editor)).toBe('tag:launch');

  // The Search field's own Enter leaves it, with the text as typed.
  const field = screen.getByRole('textbox', { name: 'Search' });
  press({ key: 'Enter' });
  expect(document.activeElement).not.toBe(field);
  expect(textOf(editor)).toBe('tag:launch');

  editor.update(
    () => {
      const node = $createTextNode(' st');
      $getRoot().getFirstChildOrThrow<ParagraphNode>().append(node);
      node.select();
    },
    { discrete: true }
  );
  field.focus();
  await waitFor(() =>
    expect(screen.getByRole('option').textContent).toContain('status:')
  );
  press({ key: 'Enter' });
  expect(document.activeElement).not.toBe(field);
  expect(textOf(editor)).toBe('tag:launch st');
});

// A person's whole name is written over by the row picked for it, in the
// field and after an operator that names people.
it('writes the picked person over the whole name typed', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'budget Pine Martin'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(2));
  press({ key: 'ArrowDown' });
  expect(press({ key: 'Enter' }).defaultPrevented).toBe(true);
  await waitFor(() =>
    expect(textOf(editor)).toBe('budget from:pine@example.com ')
  );

  editor.update(
    () => {
      const node = $createTextNode('assignee:Pine Martin');
      $getRoot().getFirstChildOrThrow<ParagraphNode>().append(node);
      node.select();
    },
    { discrete: true }
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(1));
  expect(press({ key: 'Enter' }).defaultPrevented).toBe(true);
  await waitFor(() =>
    expect(textOf(editor)).toBe(
      'budget from:pine@example.com assignee:pine@example.com '
    )
  );
});

// Two channels of one name are two rows; picking one keeps that one for the
// search, where the host keeps bindings.
it('binds a channel picked from several of one name', async () => {
  const onBind = vi.fn();
  const editor = await mountField(
    { operators: true, label: 'Search', onBind },
    'in:#macronaught'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(2));
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  press({ key: 'Enter' });
  await waitFor(() => expect(textOf(editor)).toBe('in:#Macronaught '));
  expect(onBind).toHaveBeenCalledWith({
    token: 'in:#Macronaught',
    channelIds: ['team'],
  });
});

// As in Mail's field, Escape closes the rows for the edit it was pressed in:
// the same text typed again is a new edit, so its rows show.
it('offers rows closed with Escape again when the same text is typed again', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'from:'
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  press({ key: 'Escape' });
  expect(screen.queryAllByRole('option')).toHaveLength(0);

  for (const text of ['from', 'from:']) {
    editor.update(
      () => {
        const paragraph = $getRoot().getFirstChildOrThrow<ParagraphNode>();
        paragraph.clear();
        const node = $createTextNode(text);
        paragraph.append(node);
        node.select();
      },
      { discrete: true }
    );
  }
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
});

// Rows closed with Escape stay closed when focus comes back, as a dialog
// hands it back after its own keys move it; rows the keyboard left come back.
it('keeps rows closed with Escape, and offers rows left again, when focus returns', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search' },
    'type:'
  );
  const field = screen.getByRole('textbox', { name: 'Search' });
  const outside = document.createElement('button');
  document.body.append(outside);
  onTestFinished(() => outside.remove());
  await waitFor(() =>
    expect(screen.getAllByRole('option').length).toBeGreaterThan(1)
  );

  press({ key: 'Escape' });
  expect(screen.queryAllByRole('option')).toHaveLength(0);
  outside.focus();
  field.focus();
  expect(screen.queryAllByRole('option')).toHaveLength(0);

  editor.update(
    () => {
      $getRoot().getFirstChildOrThrow<ParagraphNode>().clear();
      const node = $createTextNode('type:task st');
      $getRoot().getFirstChildOrThrow<ParagraphNode>().append(node);
      node.select();
    },
    { discrete: true }
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(1));
  press({ key: 'ArrowDown' });
  press({ key: 'ArrowDown' });
  expect(document.activeElement).not.toBe(field);
  field.focus();
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(1));
});

// Escape never clears in the Search view: it closes the suggestions, then
// leaves the field for the results with what is typed intact.
it('closes the suggestions, then leaves the field, keeping the search, on Escape', async () => {
  const leaveToResults = vi.fn();
  const editor = await mountField(
    { operators: true, label: 'Search', clearCommand: {}, leaveToResults },
    'from:',
    true
  );
  const field = screen.getByRole('textbox', { name: 'Search' });
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));

  pressAndRelease('Escape');
  expect(screen.queryAllByRole('option')).toHaveLength(0);
  expect(document.activeElement).toBe(field);

  pressAndRelease('Escape');
  expect(document.activeElement).not.toBe(field);
  expect(leaveToResults).toHaveBeenCalledOnce();

  pressAndRelease('Escape');
  expect(textOf(editor)).toBe('from:');
});

// Two quick presses with no suggestions open leave the search as typed.
it('keeps a typed search through repeated Escapes', async () => {
  const editor = await mountField(
    { label: 'Search', clearCommand: {} },
    'budget',
    true
  );

  pressAndRelease('Escape');
  pressAndRelease('Escape');

  expect(textOf(editor)).toBe('budget');
});

/** Puts the cursor `offset` characters into the field's text. */
const placeCursor = (editor: LexicalEditor, offset: number) =>
  editor.update(
    () => {
      $getRoot()
        .getFirstChildOrThrow<ParagraphNode>()
        .getFirstChild<TextNode>()
        ?.select(offset, offset);
    },
    { discrete: true }
  );

// Cmd+Backspace on a Mac (Ctrl here, where the tests run) clears the whole
// field wherever the cursor is, and Cmd+Z brings it back in one step.
it('clears the whole search on its key, and Cmd+Z brings it back', async () => {
  const editor = await mountField(
    { label: 'Search', clearCommand: { hotkey: 'cmd+backspace' } },
    'budget review',
    true
  );
  const field = screen.getByRole('textbox', { name: 'Search' });
  placeCursor(editor, 6);

  pressAndRelease('Backspace', { ctrlKey: true });

  await waitFor(() => expect(textOf(editor)).toBe(''));
  expect(document.activeElement).toBe(field);

  pressAndRelease('z', { ctrlKey: true });

  await waitFor(() => expect(textOf(editor)).toBe('budget review'));
});

it('brings a search cleared with the clear button back on Cmd+Z', async () => {
  const editor = await mountField(
    { label: 'Search', clearCommand: {} },
    'budget',
    true
  );
  const field = screen.getByRole('textbox', { name: 'Search' });

  screen.getByRole('button', { name: 'Clear search' }).click();
  await waitFor(() => expect(textOf(editor)).toBe(''));
  expect(document.activeElement).toBe(field);

  pressAndRelease('z', { ctrlKey: true });

  await waitFor(() => expect(textOf(editor)).toBe('budget'));
});

// The clear button is the field's too: Tab reaches it, and its Escape leaves
// for the results and its clear key clears, as in the field.
it('leaves for the results on Escape from the clear button, and clears on its key', async () => {
  const leaveToResults = vi.fn();
  const editor = await mountField(
    {
      label: 'Search',
      clearCommand: { hotkey: 'cmd+backspace' },
      leaveToResults,
    },
    'budget',
    true
  );
  const clear = screen.getByRole('button', { name: 'Clear search' });
  clear.focus();

  pressAndRelease('Escape');

  expect(leaveToResults).toHaveBeenCalledOnce();
  expect(textOf(editor)).toBe('budget');

  clear.focus();
  pressAndRelease('Backspace', { ctrlKey: true });

  await waitFor(() => expect(textOf(editor)).toBe(''));
});

// The rail keeps the field's scope, but the clear key there is not the field's.
it('keeps a typed search on the clear key from the sidebar rail', async () => {
  const editor = await mountField(
    { label: 'Search', clearCommand: { hotkey: 'cmd+backspace' } },
    'budget',
    true
  );
  screen.getByRole('button', { name: 'Create' }).focus();

  pressAndRelease('Backspace', { ctrlKey: true });

  expect(textOf(editor)).toBe('budget');
});

// Command K lists the commands of where the keyboard is as it opens, and runs
// Clear search with the cursor in its own field, with or without a key.
it('clears a typed search from Command K, opened with suggestions showing', async () => {
  const editor = await mountField(
    { operators: true, label: 'Search', clearCommand: {} },
    'from:',
    true
  );
  await waitFor(() => expect(screen.getAllByRole('option').length).toBe(3));
  const listed = getActiveCommandsFromScope(activeScope(), {
    sortByScopeLevel: false,
    hideShadowedCommands: false,
    hideCommandsWithoutHotkeys: false,
    ignoreInputFocused: true,
  }).find((command) => command.hotkeyToken === TOKENS.soup.clearSearch);
  expect(listed).toBeDefined();
  const commandField = document.createElement('input');
  document.body.append(commandField);
  onTestFinished(() => commandField.remove());
  commandField.focus();

  if (listed) runCommand(listed);

  expect(textOf(editor)).toBe('');
});

// Command K's Search for closes the menu on Escape; it keeps what is typed.
it('leaves a field without a clear command with its text', async () => {
  const editor = await mountField({ label: 'Search for' }, 'budget', true);
  const field = screen.getByRole('textbox', { name: 'Search for' });

  pressAndRelease('Escape');

  expect(document.activeElement).not.toBe(field);
  expect(textOf(editor)).toBe('budget');
});
