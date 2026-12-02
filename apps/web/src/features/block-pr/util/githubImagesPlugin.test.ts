// @vitest-environment jsdom
import { setEditorStateFromMarkdown } from '@core/component/LexicalMarkdown/utils';
import { $isLinkNode } from '@lexical/link';
import { $isListItemNode } from '@lexical/list';
import { $isTableCellNode } from '@lexical/table';
import {
  $isImageNode,
  normalizeGithubMarkdown,
  StaticRenderNodeTypes,
} from '@macro-inc/lexical-core';
import {
  $getRoot,
  $isElementNode,
  $isParagraphNode,
  $isTextNode,
  createEditor,
  type LexicalNode,
} from 'lexical';
import { describe, expect, it, vi } from 'vitest';
import {
  githubImageLinks,
  githubImagesPlugin,
  unwrapLinkedImages,
} from './githubImagesPlugin';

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
const SHOT_800_URL = 'https://example.com/shots/open%20800.png';
const GIF = 'https://raw.githubusercontent.com/acme/app/main/current-gantt.gif';

/**
 * Renders GitHub Markdown as the PR description does and lists what it
 * shows, in order: `cell` and `block` start a table cell or a paragraph,
 * `item` a list item, then `image <url> <alt>`, `link <text>`, and `text`.
 */
function render(raw: string, withPlugin = true): string[] {
  const editor = createEditor({
    nodes: StaticRenderNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
  if (withPlugin) githubImagesPlugin(() => raw)(editor);
  const markdown = withPlugin ? unwrapLinkedImages(raw) : raw;
  setEditorStateFromMarkdown(
    editor,
    normalizeGithubMarkdown(markdown),
    'internal'
  );

  return editor.read(() => {
    const out: string[] = [];
    const visit = (node: LexicalNode) => {
      if ($isImageNode(node)) {
        out.push(`image ${node.getUrl()} ${node.getAlt()}`.trim());
        return;
      }
      if ($isLinkNode(node)) {
        out.push(`link ${node.getTextContent()}`);
        return;
      }
      if ($isTextNode(node)) {
        const text = node.getTextContent().trim();
        if (text) out.push(`text ${text}`);
        return;
      }
      if ($isTableCellNode(node)) out.push('cell');
      else if ($isListItemNode(node)) out.push('item');
      else if ($isParagraphNode(node)) out.push('block');
      if ($isElementNode(node)) node.getChildren().forEach(visit);
    };
    visit($getRoot());
    return out;
  });
}

const table = (...rows: string[]) =>
  ['| | |', '| --- | --- |', ...rows.map((row) => `| ${row} |`)].join('\n');

describe('githubImageLinks', () => {
  it('keys Markdown and HTML images by URL with their link texts', () => {
    const links = githubImageLinks(
      [
        `![open 360](${SHOT_360})`,
        `<img alt="it&#39;s 800" src="${SHOT_800}" width="400">`,
        `<img src="${GIF}">`,
        `[notes](${SHOT_360})`,
        '`![in code](https://example.com/code.png)`',
        '```',
        '![in a fence](https://example.com/fence.png)',
        '```',
      ].join('\n')
    );
    expect([...links]).toEqual([
      [SHOT_360, ['open 360']],
      [SHOT_800, ["it's 800"]],
      [GIF, [GIF]],
    ]);
  });
});

describe('unwrapLinkedImages', () => {
  it('drops the link around an image, Markdown or HTML, outside code', () => {
    expect(
      unwrapLinkedImages(
        `[![gantt](${GIF})](${GIF}) <a href="${GIF}"><img src="${GIF}"></a> \`[![x](a.png)](b)\``
      )
    ).toBe(`![gantt](${GIF}) <img src="${GIF}"> \`[![x](a.png)](b)\``);
  });
});

describe('githubImagesPlugin', () => {
  it('without it, images in table cells import as links', () => {
    expect(render(table(`360px | ![open 360](${SHOT_360})`), false)).toEqual([
      'cell',
      'block',
      'cell',
      'block',
      'cell',
      'block',
      'text 360px',
      'cell',
      'block',
      'link open 360',
    ]);
  });

  it('renders an image alone in a table cell as an image, Markdown or HTML', () => {
    expect(
      render(
        table(
          `360px | ![open 360](${SHOT_360})`,
          `800px | <img alt="open 800" src="${SHOT_800}" width="400">`
        )
      ).filter((token) => token.startsWith('image'))
    ).toEqual([`image ${SHOT_360} open 360`, `image ${SHOT_800_URL} open 800`]);
  });

  it('renders a linked image in a cell as the image', () => {
    expect(
      render(
        table(
          `Gantt | [![Gantt status click opens task details](${GIF})](${GIF})`,
          `HTML | <a href="${GIF}"><img src="${GIF}"></a>`
        )
      ).filter((token) => !token.startsWith('cell') && token !== 'block')
    ).toEqual([
      'text Gantt',
      `image ${GIF} Gantt status click opens task details`,
      'text HTML',
      `image ${GIF}`,
    ]);
  });

  it('splits a paragraph around an image that shares its line', () => {
    expect(
      render(`After, phone: <img src="${SHOT_360}" width="240"> and more`)
    ).toEqual([
      'block',
      'text After, phone:',
      `image ${SHOT_360}`,
      'block',
      'text and more',
    ]);
  });

  it('renders two images in one cell as two images', () => {
    expect(
      render(table(`both | ![before](${SHOT_360}) ![after](${GIF})`))
    ).toEqual([
      'cell',
      'block',
      'cell',
      'block',
      'cell',
      'block',
      'text both',
      'cell',
      `image ${SHOT_360} before`,
      `image ${GIF} after`,
    ]);
  });

  it('renders an image in a list item inside the item', () => {
    expect(render(`- shot ![open 360](${SHOT_360})`)).toEqual([
      'item',
      'text shot',
      `image ${SHOT_360} open 360`,
    ]);
  });

  it('keeps a link written as a link, even to an image URL', () => {
    expect(
      render(
        [
          `![shot](${SHOT_360})`,
          '',
          table(
            `notes | [notes](${SHOT_360}) and the log`,
            `full size | [full size](${SHOT_360})`,
            'page | [open](https://example.com/page.png)'
          ),
        ].join('\n')
      ).filter((token) => token.startsWith('image') || token.startsWith('link'))
    ).toEqual([
      `image ${SHOT_360} shot`,
      'link notes',
      'link full size',
      'link open',
    ]);
  });
});
