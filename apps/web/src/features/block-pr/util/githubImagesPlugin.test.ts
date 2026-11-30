// @vitest-environment jsdom
import { setEditorStateFromMarkdown } from '@core/component/LexicalMarkdown/utils';
import { $isLinkNode } from '@lexical/link';
import { $isTableCellNode } from '@lexical/table';
import {
  $isImageNode,
  normalizeGithubMarkdown,
  StaticRenderNodeTypes,
} from '@macro-inc/lexical-core';
import { $getRoot, createEditor, type LexicalNode } from 'lexical';
import { describe, expect, it, vi } from 'vitest';
import { githubImagesPlugin, githubImageUrls } from './githubImagesPlugin';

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

const SHOT_360 =
  'https://github.com/acme/app/raw/4ca62c4759dca72c35b229bff020f022aed43ed6/pr-1/open-360.png';
const SHOT_800 = 'https://example.com/shots/open 800.png';

/** A PR description's screenshot table, as agents write it. */
const SCREENSHOT_TABLE = [
  'Screenshots:',
  '',
  '| | |',
  '| --- | --- |',
  `| 360px, Search open | ![open 360](${SHOT_360}) |`,
  `| 800px, one row | <img alt="open 800" src="${SHOT_800}" width="400"> |`,
  `| A link, not an image | [notes](${SHOT_360}) and more |`,
].join('\n');

type Found = { kind: 'image' | 'link'; url: string; alt: string };

/** Images and links in table cells, in document order. */
function renderCells(raw: string, withPlugin: boolean): Found[] {
  const editor = createEditor({
    nodes: StaticRenderNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
  if (withPlugin) {
    githubImagesPlugin(() => raw)(editor);
  }
  setEditorStateFromMarkdown(editor, normalizeGithubMarkdown(raw), 'internal');

  return editor.read(() => {
    const found: Found[] = [];
    const visit = (node: LexicalNode, inCell: boolean) => {
      const cell = inCell || $isTableCellNode(node);
      if (cell && $isImageNode(node)) {
        found.push({ kind: 'image', url: node.getUrl(), alt: node.getAlt() });
      }
      if (cell && $isLinkNode(node)) {
        found.push({
          kind: 'link',
          url: node.getURL(),
          alt: node.getTextContent(),
        });
      }
      if ('getChildren' in node && typeof node.getChildren === 'function') {
        for (const child of node.getChildren() as LexicalNode[]) {
          visit(child, cell);
        }
      }
    };
    visit($getRoot(), false);
    return found;
  });
}

describe('githubImageUrls', () => {
  it('collects Markdown and HTML image sources, not links', () => {
    const urls = githubImageUrls(SCREENSHOT_TABLE);
    expect([...urls]).toEqual([SHOT_360, SHOT_800]);
  });
});

describe('githubImagesPlugin', () => {
  it('without it, images in table cells import as links', () => {
    expect(
      renderCells(SCREENSHOT_TABLE, false).map((found) => found.kind)
    ).toEqual(['link', 'link', 'link']);
  });

  it('renders an image alone in a table cell as an image', () => {
    expect(renderCells(SCREENSHOT_TABLE, true)).toEqual([
      { kind: 'image', url: SHOT_360, alt: 'open 360' },
      {
        kind: 'image',
        url: 'https://example.com/shots/open%20800.png',
        alt: 'open 800',
      },
      { kind: 'link', url: SHOT_360, alt: 'notes' },
    ]);
  });

  it('leaves a cell link to a URL that was never an image alone', () => {
    const raw = [
      '| a | b |',
      '| --- | --- |',
      '| shot | [open](https://example.com/page.png) |',
    ].join('\n');
    expect(renderCells(raw, true)).toEqual([
      { kind: 'link', url: 'https://example.com/page.png', alt: 'open' },
    ]);
  });
});
