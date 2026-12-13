import { $isCodeNode } from '@lexical/code';
import { $isLinkNode } from '@lexical/link';
import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
} from '@lexical/markdown';
import { $isTableCellNode, $isTableNode } from '@lexical/table';
import {
  $createLineBreakNode,
  $createParagraphNode,
  $createTextNode,
  $findMatchingParent,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isRangeSelection,
  $isTextNode,
  createEditor,
  type LexicalNode,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import {
  RegisteredNodesByType,
  StaticRenderNodeTypes,
  SupportedNodeTypes,
  type ValidNode,
} from '../node-list';
import {
  $createDetailsNode,
  $createDetailsSummaryNode,
  $insertAfterDetailsSummary,
  $isDetailsNode,
  $isDetailsSummaryNode,
  $normalizeDetailsChildren,
  $normalizeDetailsSummary,
  $unwrapDetailsOnBackspace,
  DetailsNode,
  DetailsSummaryNode,
} from '../nodes/DetailsNode';
import { $isImageNode } from '../nodes/ImageNode';
import { ALL_TRANSFORMERS } from '../transformers';
import { normalizeGithubMarkdown } from '../utils/github-markdown';

const ICON =
  'https://storage.googleapis.com/coderabbit_public_assets/review-comment-icons-v1/bot.svg';

/** A CodeRabbit review comment in the shape its bot posts. */
const CODERABBIT_COMMENT = `<!-- coderabbit-ai-generated:v1 -->

**<picture><img src="${ICON}" width="16" height="16" align="absmiddle" alt=""></picture> Minor** · **Functional Correctness**

**Load later pages when the visible entries are fewer than the limit.**

<details>
<summary><picture><source media="(prefers-color-scheme: dark)" srcset="${ICON}"><img src="${ICON}" width="16" height="16" alt=""></picture> Prompt for AI Agents</summary>
<dl>
<dd>
<br>

\`\`\`
Review comment at <details> around lines 113 - 118
\`\`\`

</dd>
</dl>
</details>

<h6>
<details>
<summary>Review info</summary>
<dl>
<dd>

- **Repository**: [org/repo](<https://github.com/org/repo>)

<details>
<summary><strong>Merge Risk:</strong> <strong><picture><img src="${ICON}" width="16" height="16" alt=""></picture> Low</strong> · up to <code>b215c</code></summary>

Nested body.

</details>

</dd>
</dl>
</details>
</h6>

- [ ] <!-- {"checkboxId":"1"} --> Fix comments

<!-- This is an auto-generated comment by CodeRabbit -->`;

function importMarkdown(
  markdown: string,
  nodes: readonly ValidNode[] = StaticRenderNodeTypes
) {
  const editor = createEditor({
    nodes,
    onError: (error) => {
      throw error;
    },
  });
  const transformers = ALL_TRANSFORMERS.filter(
    (transformer) =>
      !('dependencies' in transformer) ||
      transformer.dependencies.every((node) => editor.hasNode(node))
  );
  editor.update(() => $convertFromMarkdownString(markdown, transformers), {
    discrete: true,
  });
  return { editor, transformers };
}

function collect<T extends LexicalNode>(
  node: LexicalNode,
  guard: (node: LexicalNode) => node is T
): T[] {
  const found = guard(node) ? [node] : [];
  if (!$isElementNode(node)) return found;
  return found.concat(
    ...node.getChildren().map((child) => collect(child, guard))
  );
}

function texts(node: LexicalNode): string[] {
  return collect(node, $isTextNode).map((text) => text.getTextContent());
}

describe('normalizeGithubMarkdown', () => {
  it('drops marker comments, wrapper tags and decorative icons', () => {
    const markdown = normalizeGithubMarkdown(CODERABBIT_COMMENT);
    expect(markdown).not.toMatch(/<!--|<\/?(?:dl|dd|picture|source|img|h6)\b/);
    expect(markdown).toContain('**Minor** · **Functional Correctness**');
    expect(markdown).toContain('<summary>Prompt for AI Agents</summary>');
    expect(markdown).toContain('[org/repo](https://github.com/org/repo)');
    expect(markdown).toContain(
      '<summary>**Merge Risk:** **Low** · up to `b215c`</summary>'
    );
    expect(markdown).toContain('- [ ] Fix comments');
  });

  it('decodes entities in HTML code, which becomes a code span', () => {
    expect(normalizeGithubMarkdown('<code>&lt;div&gt;</code>')).toBe('`<div>`');
  });

  it('leaves fenced code and code spans as written', () => {
    const markdown = normalizeGithubMarkdown(
      '`<br>` and <b>bold</b>\n\n```html\n<div><!-- kept --></div>\n```'
    );
    expect(markdown).toBe(
      '`<br>` and **bold**\n\n```html\n<div><!-- kept --></div>\n```'
    );
  });

  it('keeps a lone image a block and marks one among text inline', () => {
    expect(
      normalizeGithubMarkdown(
        '<p align="center"><img alt="Screenshot" src="https://example.com/a.png"></p>'
      )
    ).toBe('![Screenshot](https://example.com/a.png)');
    expect(
      normalizeGithubMarkdown(
        'See <img width="600" alt="chart [1]" src="https://example.com/c.png"> here'
      )
    ).toBe(
      'See <m-inline-image>{"url":"https://example.com/c.png","alt":"chart \\u005b1\\u005d","constrainedWidth":600}</m-inline-image> here'
    );
    expect(normalizeGithubMarkdown(`| ![Warning](${ICON}) |`)).toBe(
      '| Warning |'
    );
  });

  it('keeps a code span with a pipe in one HTML table cell', () => {
    const { editor } = importMarkdown(
      normalizeGithubMarkdown(
        '<table><tr><th>Type</th><th>Note</th></tr><tr><td><code>string | null</code></td><td>y</td></tr></table>'
      )
    );
    editor.read(() => {
      const rows = collect($getRoot(), $isTableNode)[0]?.getChildren() ?? [];
      expect(
        rows.map((row) =>
          $isElementNode(row)
            ? row.getChildren().map((cell) => cell.getTextContent())
            : []
        )
      ).toEqual([
        ['Type', 'Note'],
        ['string | null', 'y'],
      ]);
    });
  });

  it('leaves an HTML table whose cells hold blocks or a table as paragraphs', () => {
    for (const cell of [
      'a<hr>b',
      '<details><summary>More</summary>x</details>',
      '<table><tr><td>inner</td></tr></table>',
    ]) {
      const markdown = normalizeGithubMarkdown(
        `<table><tr><td>${cell}</td><td>other</td></tr></table>`
      );
      expect(markdown).not.toMatch(/<\/?t[rdh]\b|\| --- \|.*\n.*\| --- \|/);
      expect(markdown).toContain('other');
    }
  });

  it('keeps a code span in an image attribute inside valid tag JSON', () => {
    const { editor } = importMarkdown(
      normalizeGithubMarkdown(
        [
          `<img width="600" alt='\`a"b\`' src="https://example.com/a.png">`,
          '',
          `See <img alt='\`c"d\`' src="https://example.com/b.png"> here`,
          '',
          '<table><tr><td>x <img alt="`e|f`" src="https://example.com/c.png"></td></tr></table>',
        ].join('\n')
      )
    );
    editor.read(() => {
      expect(
        collect($getRoot(), $isImageNode).map((image) => image.getAlt())
      ).toEqual(['`a"b`', '`c"d`', '`e|f`']);
    });
  });

  it('keeps an HTML image whose URL holds parentheses or spaces whole', () => {
    expect(
      normalizeGithubMarkdown(
        'A <img width="200" alt="x" src="https://example.com/a (1).png?t=(b)"> b'
      )
    ).toBe(
      'A <m-inline-image>{"url":"https://example.com/a%20%281%29.png?t=%28b%29","alt":"x","constrainedWidth":200}</m-inline-image> b'
    );
  });

  it('turns an HTML table into a pipe table, one row per line', () => {
    expect(
      normalizeGithubMarkdown(
        '<table><tr><th>Before</th><th>After</th></tr><tr><td><p>one</p><p>a | b</p></td><td>two<br>three</td><td>extra</td></tr></table>'
      )
    ).toBe(
      '| Before | After |  |\n| --- | --- | --- |\n| one\\na \\| b | two\\nthree | extra |'
    );
  });

  it('converts links, headings, rules, lists and alerts', () => {
    expect(
      normalizeGithubMarkdown(
        '<h3>Title</h3>\n<a href="https://example.com?a=1&amp;b=2">site</a><hr><ul><li>one</li><li>two</li></ul>\n\n> [!WARNING]\n> Careful'
      )
    ).toBe(
      '### Title\n\n[site](https://example.com?a=1&b=2)\n\n---\n\n- one\n\n- two\n\n> **Warning**\n> Careful'
    );
  });
});

describe('GitHub images', () => {
  it('import sized at most the size the author gave, with their box', () => {
    const { editor } = importMarkdown(
      normalizeGithubMarkdown(
        [
          '<img width="1408" height="926" alt="Shot [1] &lt;/m-image&gt;" src="https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3" />',
          '',
          '<p align="center"><img width="600px" src="https://example.com/a.png"></p>',
          '',
          '![Plain](https://example.com/b.png)',
        ].join('\n')
      )
    );
    editor.read(() => {
      const images = collect($getRoot(), $isImageNode).map((image) => ({
        url: image.getUrl(),
        alt: image.getAlt(),
        width: image.getWidth(),
        height: image.getHeight(),
        constrainedWidth: image.getConstrainedWidth(),
        constrainedHeight: image.getConstrainedHeight(),
      }));
      expect(images).toEqual([
        {
          url: 'https://github.com/user-attachments/assets/e219d3e6-d2cd-4222-8f04-9838f84db1a3',
          alt: 'Shot [1] </m-image>',
          width: 1408,
          height: 926,
          constrainedWidth: 1408,
          constrainedHeight: 926,
        },
        {
          url: 'https://example.com/a.png',
          alt: '',
          width: 0,
          height: 0,
          constrainedWidth: 600,
          constrainedHeight: undefined,
        },
        {
          url: 'https://example.com/b.png',
          alt: 'Plain',
          width: 0,
          height: 0,
          constrainedWidth: undefined,
          constrainedHeight: undefined,
        },
      ]);
    });
  });
});

describe('GitHub images among text, in links and in tables', () => {
  const A = 'https://example.com/a.png';
  const B = 'https://example.com/b.png';

  function images(markdown: string) {
    const { editor } = importMarkdown(normalizeGithubMarkdown(markdown));
    return editor.read(() =>
      collect($getRoot(), $isImageNode).map((image) => ({
        url: image.getUrl(),
        alt: image.getAlt(),
        parent: image.getParent()?.getType(),
        link: $findMatchingParent(image, $isLinkNode)?.getURL(),
        inCell: $findMatchingParent(image, $isTableCellNode) !== null,
        constrainedWidth: image.getConstrainedWidth(),
      }))
    );
  }

  it('import in place in a sentence, keeping the text around them', () => {
    const { editor } = importMarkdown(
      normalizeGithubMarkdown(
        `Status ![ok](${A}) then <img width="40" src="${B}"> done`
      )
    );
    editor.read(() => {
      const paragraph = $getRoot().getFirstChildOrThrow();
      expect(
        $isElementNode(paragraph) &&
          paragraph.getChildren().map((child) => child.getType())
      ).toEqual(['text', 'image', 'text', 'image', 'text']);
      expect(texts(paragraph)).toEqual(['Status ', ' then ', ' done']);
    });
    expect(
      images(`Status ![ok](${A}) then <img width="40" src="${B}"> done`)
    ).toEqual([
      {
        url: A,
        alt: 'ok',
        parent: 'paragraph',
        link: undefined,
        inCell: false,
        constrainedWidth: undefined,
      },
      {
        url: B,
        alt: '',
        parent: 'paragraph',
        link: undefined,
        inCell: false,
        constrainedWidth: 40,
      },
    ]);
  });

  it('import side by side when several share a line', () => {
    expect(
      images(`![one](${A}) ![two](${B})`).map((image) => image.parent)
    ).toEqual(['paragraph', 'paragraph']);
  });

  it('import inside their link, from Markdown or HTML', () => {
    expect(
      images(
        [
          `[![Linked](${A})](https://example.com/target)`,
          '',
          `<a href="https://example.com/other"><img alt="html" width="200" src="${B}"></a>`,
        ].join('\n')
      )
    ).toEqual([
      {
        url: A,
        alt: 'Linked',
        parent: 'link',
        link: 'https://example.com/target',
        inCell: false,
        constrainedWidth: undefined,
      },
      {
        url: B,
        alt: 'html',
        parent: 'link',
        link: 'https://example.com/other',
        inCell: false,
        constrainedWidth: 200,
      },
    ]);
  });

  it('import in the cells of Markdown and HTML tables', () => {
    const markdown = [
      '| Before | After |',
      '| --- | --- |',
      `| ![before](${A}) | ![after](${B}) |`,
      '',
      `<table><tr><td><img alt="left" src="${A}"></td><td><img width="200" alt="right" src="${B}"></td></tr></table>`,
    ].join('\n');
    const { editor } = importMarkdown(normalizeGithubMarkdown(markdown));
    editor.read(() => {
      expect(collect($getRoot(), $isTableNode)).toHaveLength(2);
    });
    expect(images(markdown)).toEqual([
      {
        url: A,
        alt: 'before',
        parent: 'paragraph',
        link: undefined,
        inCell: true,
        constrainedWidth: undefined,
      },
      {
        url: B,
        alt: 'after',
        parent: 'paragraph',
        link: undefined,
        inCell: true,
        constrainedWidth: undefined,
      },
      {
        url: A,
        alt: 'left',
        parent: 'paragraph',
        link: undefined,
        inCell: true,
        constrainedWidth: undefined,
      },
      {
        url: B,
        alt: 'right',
        parent: 'paragraph',
        link: undefined,
        inCell: true,
        constrainedWidth: 200,
      },
    ]);
  });

  it('import with pipes in their URL or alt text inside a table row', () => {
    expect(
      images(
        [
          `<table><tr><td><img alt="a|b" src="https://example.com/a.png?q=1|2"></td></tr></table>`,
          '',
          '| Shot |',
          '| --- |',
          `| ![c\\|d](${B}) |`,
        ].join('\n')
      ).map((image) => [image.url, image.alt, image.inCell])
    ).toEqual([
      ['https://example.com/a.png?q=1|2', 'a|b', true],
      [B, 'c|d', true],
    ]);
  });

  it('import beside text in a list item', () => {
    expect(
      images(`- Fixed the header ![shot](${A}) as shown`).map(
        (image) => image.parent
      )
    ).toEqual(['listitem']);
  });

  it('export back to the tag they import from', () => {
    const { editor, transformers } = importMarkdown(
      normalizeGithubMarkdown(`See <img width="40" alt="a" src="${A}"> now`)
    );
    const markdown = editor.read(() => $convertToMarkdownString(transformers));
    expect(markdown).toBe(
      `See <m-inline-image>{"url":"${A}","alt":"a","constrainedWidth":40}</m-inline-image> now`
    );
  });

  it('stay text when the tag is malformed', () => {
    const { editor } = importMarkdown(
      'a <m-inline-image>{"alt":"x"}</m-inline-image> b'
    );
    editor.read(() => {
      expect(collect($getRoot(), $isImageNode)).toHaveLength(0);
      expect(texts($getRoot()).join('')).toContain('<m-inline-image>');
    });
  });
});

describe('GitHub details sections', () => {
  it('import as collapsible nodes, nested, with code kept literal', () => {
    const { editor } = importMarkdown(
      normalizeGithubMarkdown(CODERABBIT_COMMENT),
      RegisteredNodesByType.markdown
    );
    editor.read(() => {
      const root = $getRoot();
      const details = collect(root, $isDetailsNode);
      expect(details).toHaveLength(3);

      const summaries = details.map((node) => {
        const summary = node.getFirstChild();
        expect($isDetailsSummaryNode(summary)).toBe(true);
        return summary?.getTextContent();
      });
      expect(summaries).toEqual([
        'Prompt for AI Agents',
        'Review info',
        'Merge Risk: Low · up to b215c',
      ]);

      const [prompt, info] = details as [DetailsNode, DetailsNode];
      const code = collect(prompt, $isCodeNode);
      expect(code.map((node) => node.getTextContent())).toEqual([
        'Review comment at <details> around lines 113 - 118',
      ]);
      expect(collect(info, $isDetailsNode)).toHaveLength(2);
      expect(collect(info, $isLinkNode).map((link) => link.getURL())).toContain(
        'https://github.com/org/repo'
      );
      expect(texts(root).join('')).not.toMatch(/<\/?(?:dl|dd|summary|img)/);
    });
  });

  it('keep a quote whole when it holds blocks and a section', () => {
    const { editor } = importMarkdown(
      normalizeGithubMarkdown(
        '> [!IMPORTANT]\n> ## Review skipped\n>\n> <details>\n> <summary><strong>Run configuration</strong></summary>\n>\n> - **Plan**: Advanced\n>\n> </details>\n>\n> - [ ] <!-- {} --> Trigger review'
      )
    );
    editor.read(() => {
      const root = $getRoot();
      const quotes = root.getChildren();
      expect(quotes.map((node) => node.getType())).toEqual(['quote']);
      const [quote] = quotes;
      const text = quote?.getTextContent() ?? '';
      expect(text).toContain('Important');
      expect(text).not.toMatch(/##|\[!|- \[ \]|<details|<summary/);
      const [details] = collect(root, $isDetailsNode);
      expect(details?.getFirstChild()?.getTextContent()).toBe(
        'Run configuration'
      );
    });
  });

  it('honors `open` and labels a section without a summary', () => {
    const { editor } = importMarkdown('<details open>\n\nBody\n\n</details>');
    editor.read(() => {
      const [details] = collect($getRoot(), $isDetailsNode);
      expect(details?.isOpen()).toBe(true);
      expect(details?.getFirstChild()?.getTextContent()).toBe('Details');
    });
  });

  it.each([
    '<details>\n<summary>**Summary**</summary>\n\nBody text\n\n</details>',
    '<details open>\n<summary></summary>\n\nBody text\n\n</details>',
  ])(
    'preserves the title and open state through Markdown and JSON',
    (source) => {
      const { editor, transformers } = importMarkdown(
        source,
        SupportedNodeTypes
      );
      const restored = editor.parseEditorState(
        editor.getEditorState().toJSON()
      );
      const exported = restored.read(
        () => $convertToMarkdownString(transformers),
        { editor }
      );
      expect(exported).toBe(source);
    }
  );

  it('applies a changed open state through the JSON update used by collaboration', () => {
    const { editor } = importMarkdown(
      '<details>\n<summary>Title</summary>\n</details>'
    );
    editor.update(
      () => {
        const details = $getRoot().getFirstChild();
        if (!$isDetailsNode(details)) throw new Error('Expected a toggle');
        details.updateFromJSON({ ...details.exportJSON(), open: true });
      },
      { discrete: true }
    );
    expect(
      editor.read(() => collect($getRoot(), $isDetailsNode)[0]?.isOpen())
    ).toBe(true);
  });

  it('round trips heading-like multiline titles and literal delimiter text', () => {
    const { editor, transformers } = importMarkdown(
      '<details open>\n<summary>Title</summary>\n\nBody\n\n</details>'
    );
    editor.update(
      () => {
        const [details] = collect($getRoot(), $isDetailsNode);
        const summary = details?.getFirstChild();
        if (!$isDetailsSummaryNode(summary))
          throw new Error('Expected a title');
        summary
          .clear()
          .append(
            $createTextNode('# Quarter plans'),
            $createLineBreakNode(),
            $createTextNode('Second line').toggleFormat('bold')
          );
        details.append(
          $createParagraphNode().append(
            $createTextNode('Literal </details> mark').toggleFormat('italic')
          )
        );
        details.append(
          $createParagraphNode().append(
            $createTextNode('</details>').toggleFormat('code')
          )
        );
        details.append(
          $createParagraphNode().append($createTextNode('Last body line'))
        );
      },
      { discrete: true }
    );

    const markdown = editor
      .getEditorState()
      .read(() => $convertToMarkdownString(transformers));
    const restored = importMarkdown(markdown).editor;
    restored.read(() => {
      const [details] = collect($getRoot(), $isDetailsNode);
      expect(
        details?.getChildren().map((node) => node.getTextContent())
      ).toEqual([
        '# Quarter plans\nSecond line',
        'Body',
        'Literal </details> mark',
        '</details>',
        'Last body line',
      ]);
      expect(
        collect(details!, $isTextNode).map((text) => [
          text.getTextContent(),
          text.hasFormat('bold'),
          text.hasFormat('italic'),
          text.hasFormat('code'),
        ])
      ).toContainEqual(['Literal </details> mark', false, true, false]);
    });
    expect(
      restored
        .getEditorState()
        .read(() => $convertToMarkdownString(transformers))
    ).toBe(markdown);
  });

  it('normalizes missing and stray summaries and lifts blocks out of titles', () => {
    const editor = createEditor({ nodes: SupportedNodeTypes });
    editor.registerNodeTransform(DetailsNode, $normalizeDetailsChildren);
    editor.registerNodeTransform(DetailsSummaryNode, $normalizeDetailsSummary);
    editor.update(
      () => {
        const details = $createDetailsNode();
        const body = $createParagraphNode().append(
          $createTextNode('Original body')
        );
        const stray = $createDetailsSummaryNode().append(
          $createTextNode('Stray')
        );
        const loose = $createDetailsSummaryNode().append(
          $createTextNode('Loose')
        );
        details.append(body, stray);
        $getRoot().append(details, loose);
      },
      { discrete: true }
    );
    editor.update(
      () => {
        const details = $getRoot().getFirstChild();
        if (!$isDetailsNode(details)) throw new Error('Expected a toggle');
        const summary = details.getFirstChild();
        if (!$isDetailsSummaryNode(summary))
          throw new Error('Expected a title');
        summary.append(
          $createTextNode('Title'),
          $createParagraphNode().append($createTextNode('Lifted first')),
          $createParagraphNode().append($createTextNode('Lifted second'))
        );
      },
      { discrete: true }
    );
    editor.read(() => {
      const details = $getRoot().getFirstChild();
      if (!$isDetailsNode(details)) throw new Error('Expected a toggle');
      expect(
        details
          .getChildren()
          .map((node) => [node.getType(), node.getTextContent()])
      ).toEqual([
        ['details-summary', 'Title'],
        ['paragraph', 'Lifted first'],
        ['paragraph', 'Lifted second'],
        ['paragraph', 'Original body'],
        ['paragraph', 'Stray'],
      ]);
      expect($getRoot().getLastChild()?.getType()).toBe('paragraph');
    });
  });

  it.each([
    {
      open: true,
      blocks: [{ open: true, children: ['Title ', 'body', 'Existing body'] }],
    },
    {
      open: false,
      blocks: [
        { open: false, children: ['Title ', 'Existing body'] },
        { open: true, children: ['body'] },
      ],
    },
  ])('splits the title on Enter with open=$open', ({ open, blocks }) => {
    const { editor } = importMarkdown(
      `<details${open ? ' open' : ''}>\n<summary>Title body</summary>\n\nExisting body\n\n</details>`
    );
    editor.update(
      () => {
        const [details] = collect($getRoot(), $isDetailsNode);
        const [text] = collect(details, $isTextNode);
        text.select(6, 6);
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) throw new Error('Expected a caret');
        expect($insertAfterDetailsSummary(selection)).toBe(true);
      },
      { discrete: true }
    );
    editor.read(() => {
      expect(
        collect($getRoot(), $isDetailsNode).map((details) => ({
          open: details.isOpen(),
          children: details.getChildren().map((node) => node.getTextContent()),
        }))
      ).toEqual(blocks);
    });
  });

  it('unwraps the title and body in place when deleting backward at the start', () => {
    const { editor } = importMarkdown(
      'Before\n\n<details>\n<summary>Title</summary>\n\nBody\n\n</details>\n\nAfter'
    );
    editor.update(
      () => {
        const [details] = collect($getRoot(), $isDetailsNode);
        const [title] = collect(details, $isTextNode);
        title.selectStart();
        const selection = $getSelection();
        if (!$isRangeSelection(selection)) throw new Error('Expected a caret');
        expect($unwrapDetailsOnBackspace(selection)).toBe(true);
      },
      { discrete: true }
    );
    expect(
      editor.read(() =>
        $getRoot()
          .getChildren()
          .map((node) => [node.getType(), node.getTextContent()])
      )
    ).toEqual([
      ['paragraph', 'Before'],
      ['paragraph', 'Title'],
      ['paragraph', 'Body'],
      ['paragraph', 'After'],
    ]);
  });

  it('stay text when an unfiltered set runs in an editor without them', () => {
    const editor = createEditor({
      nodes: RegisteredNodesByType.chat,
      onError: (error) => {
        throw error;
      },
    });
    editor.update(
      () =>
        $convertFromMarkdownString(
          '<details>\n<summary>Hi</summary>\n\nBody\n\n</details>',
          ALL_TRANSFORMERS
        ),
      { discrete: true }
    );
    editor.read(() => {
      expect(collect($getRoot(), $isDetailsNode)).toHaveLength(0);
      expect($getRoot().getTextContent()).toContain('Body');
    });
  });

  it('stay text in editors that do not register the details nodes', () => {
    const { editor } = importMarkdown(
      '<details>\n<summary>Hi</summary>\n\nBody\n\n</details>',
      RegisteredNodesByType.calendar
    );
    editor.read(() => {
      expect(collect($getRoot(), $isDetailsNode)).toHaveLength(0);
    });
  });
});
