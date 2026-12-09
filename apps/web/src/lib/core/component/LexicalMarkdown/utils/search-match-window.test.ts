// @vitest-environment jsdom
import { $isListNode } from '@lexical/list';
import { SupportedNodeTypes } from '@macro-inc/lexical-core';
import { $getRoot, createEditor } from 'lexical';
import { describe, expect, it, vi } from 'vitest';
import { editorStateAsMarkdown, setEditorStateFromMarkdown } from '../utils';
import { windowToFirstSearchMatch } from './search-match-window';

// utils.ts imports the plugin barrel, whose leaves open the storage and
// connection-gateway sockets on import.
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

const MENTION =
  '<m-user-mention>{"userId":"macro|sam@example.com","email":"sam@example.com","displayName":"Sam Lee"}</m-user-mention>';

function windowed(markdown: string, chars: number) {
  const editor = createEditor({
    nodes: SupportedNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
  setEditorStateFromMarkdown(editor, markdown);
  const parsed = editor.getEditorState();
  const state = windowToFirstSearchMatch(editor, parsed, chars);
  editor.setEditorState(state);
  return {
    unchanged: state === parsed,
    text: state.read(() => $getRoot().getTextContent()),
    markdown: editorStateAsMarkdown(editor),
    listItems: state.read(() => {
      const list = $getRoot().getFirstChild();
      return $isListNode(list) ? list.getChildrenSize() : undefined;
    }),
  };
}

describe('windowToFirstSearchMatch', () => {
  it('keeps a row whose match already fits', () => {
    const row = windowed('Roadmap <macro_em>draft</macro_em> is ready', 20);
    expect(row.unchanged).toBe(true);
    expect(row.text).toBe('Roadmap draft is ready');
  });

  it('starts a word before a match the row has no room for', () => {
    expect(
      windowed(
        'Notes from the planning review on Tuesday, with the open questions about staffing and launch timing, and the <macro_em>roadmap</macro_em> draft',
        10
      ).text
    ).toBe('the roadmap draft');
  });

  it('skips the rest of a word the cut falls in, across formatting', () => {
    expect(
      windowed(
        'We should review **launch** timing and the <macro_em>roadmap</macro_em>',
        30
      ).text
    ).toBe('timing and the roadmap');
  });

  it('cuts inside a link where no word starts before the match', () => {
    expect(
      windowed(
        'see https://wiki.example/pages/Velvet_<macro_em>Quokka</macro_em>_Parade',
        8
      ).text
    ).toBe('et_Quokka_Parade');
  });

  it('drops a mention before the window whole', () => {
    const row = windowed(
      `${MENTION} asked whether the second draft of the quarterly <macro_em>roadmap</macro_em> covers hiring`,
      10
    );
    expect(row.text).toBe('roadmap covers hiring');
    expect(row.markdown).not.toContain('m-user-mention');
  });

  it('keeps a mention inside the window intact', () => {
    const row = windowed(
      `Following up on the planning notes from last week, ${MENTION} owns the <macro_em>roadmap</macro_em> now`,
      30
    );
    expect(row.markdown).toContain(MENTION);
    expect(row.markdown).not.toContain('Following');
  });

  it('starts at the paragraph that holds the match', () => {
    expect(
      windowed(
        'First paragraph\n\nSecond has the <macro_em>roadmap</macro_em>',
        40
      ).text
    ).toBe('Second has the roadmap');
  });

  it('starts at the line that holds the match', () => {
    expect(
      windowed(
        'Notes from the open questions\nthe <macro_em>roadmap</macro_em> is ready',
        40
      ).text
    ).toBe('the roadmap is ready');
  });

  it('leaves no empty item behind a list item it drops', () => {
    const row = windowed(
      '- https://docs.example.com/spec/q3-planning\n- notes on the <macro_em>roadmap</macro_em>',
      20
    );
    expect(row.text).toBe('notes on the roadmap');
    expect(row.listItems).toBe(1);
  });

  it('keeps a row that starts with a match wider than the row', () => {
    expect(
      windowed('<macro_em>roadmap</macro_em> covers hiring', 2).unchanged
    ).toBe(true);
  });

  it('leaves text without a match alone', () => {
    const row = windowed('First paragraph\n\nSecond one', 5);
    expect(row.unchanged).toBe(true);
  });
});
