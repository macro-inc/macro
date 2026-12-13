import { ChatMessageMarkdown } from '@core/component/AI/component/message/ChatMessageMarkdown';
import {
  normalizeGithubMarkdown,
  PENDING_REPLY_TEXT,
} from '@macro-inc/lexical-core';
import { composeAgentChatReply } from '@macro-inc/lexical-core/utils/agent-chat-reply';
import { render, waitFor } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { replaceCitations } from '../../citationsUtils';
import { MarkdownImageSourceContext } from '../../context/MarkdownImageSourceContext';
import {
  StaticLexical,
  StaticMarkdown,
  StaticMarkdownContext,
} from './StaticMarkdown';

const agentPreview = vi.hoisted(() => ({
  label: (): string => 'Loading session',
  mounted: vi.fn(),
}));

vi.mock('../../citationsUtils', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../citationsUtils')>();
  return { ...actual, replaceCitations: vi.fn(actual.replaceCitations) };
});

vi.mock('../decorator/AgentSessionMention', () => ({
  AgentSessionMention: () => {
    // Query setup can synchronously read its current reactive snapshot.
    agentPreview.mounted(agentPreview.label());
    return <span data-session-preview>{agentPreview.label()}</span>;
  },
}));

vi.mock('../decorator/BookingLinkMention', () => ({
  BookingLinkMention: (props: {
    profileId: string;
    slug?: string;
    url: string;
  }) => (
    <span data-test-booking-link={props.profileId} data-test-url={props.url}>
      {props.slug ?? props.profileId}
    </span>
  ),
}));

vi.mock('../decorator/PullRequestMention', () => ({
  PullRequestMention: (props: { id: string; url?: string; label?: string }) => (
    <span data-pr-chip={props.id || props.url}>{props.label}</span>
  ),
}));

vi.mock('@service-connection/websocket', () => ({
  ws: { send() {}, addEventListener() {}, removeEventListener() {} },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect() {},
  createConnectionWebsocketEffect() {},
  parseWebsocketPayload: () => undefined,
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { send() {}, addEventListener() {}, removeEventListener() {} },
  createWebSocketJob() {},
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
  ENABLE_STATIC_DOCUMENT_CARDS: false,
  // Forms off for this viewer: recipients still get the card.
  isFeatureEnabled: () => false,
}));
vi.mock('../decorator/DocumentCard', () => ({
  DocumentCard: (props: { blockName: string; documentId: string }) => (
    <div data-card={props.blockName} data-card-id={props.documentId} />
  ),
}));
vi.mock('../decorator/DocumentMention', () => ({
  DocumentMention: (props: { blockName: string }) => (
    <span data-mention={props.blockName} />
  ),
  DocumentMentionStatic: (props: { blockName: string }) => (
    <span data-mention={props.blockName} />
  ),
}));
vi.mock('../decorator/LazyDecorator', () => ({
  LazyDecorator: (props: { render: () => JSX.Element }) => props.render(),
}));
vi.mock('@app/features/database-query/database-query', () => ({
  DatabaseLiveQuestion: (props: {
    source: { queryId: string; title?: string; displayMode: string };
    onSave?: unknown;
  }) => (
    <output data-query-id={props.source.queryId}>
      {props.source.title} · {props.source.displayMode} ·{' '}
      {props.onSave ? 'editable' : 'read-only'}
    </output>
  ),
}));

describe('assistant message database answers', () => {
  it('renders a saved-query block in a reply as the live answer', async () => {
    const block =
      '<m-db-query>{"queryId":"0b7d2c52-6f0e-4a8e-9f1f-5b0c1d2e3f40","databaseId":"1f0e2d3c-4b5a-6978-8a9b-0c1d2e3f4a5b","title":"Open tickets","prompt":"How many open tickets?","displayMode":"table"}</m-db-query>';
    const rendered = render(() => (
      <StaticMarkdownContext>
        <ChatMessageMarkdown
          text={`Here is the answer:\n\n${block}\n\nIt updates live.`}
          generating={() => false}
        />
      </StaticMarkdownContext>
    ));
    const answer = await waitFor(() => {
      const element = rendered.container.querySelector('[data-query-id]');
      if (!element) throw new Error('Live answer not rendered');
      return element;
    });
    expect(answer.getAttribute('data-query-id')).toBe(
      '0b7d2c52-6f0e-4a8e-9f1f-5b0c1d2e3f40'
    );
    expect(answer.textContent).toBe('Open tickets · table · read-only');
    expect(rendered.container.textContent).not.toContain('m-db-query');
    expect(rendered.container.textContent).toContain('It updates live.');
    rendered.unmount();
  });

  it('shows the unavailable fallback for an older inline-SQL block', () => {
    const rendered = render(() => (
      <StaticMarkdownContext>
        <ChatMessageMarkdown
          text='<m-db-query>{"sql":"SELECT 1","prompt":"One","displayMode":"table"}</m-db-query>'
          generating={() => false}
        />
      </StaticMarkdownContext>
    ));
    expect(rendered.container.querySelector('[data-query-id]')).toBeNull();
    expect(rendered.container.textContent).toContain(
      'Unavailable database question'
    );
    rendered.unmount();
  });
});

describe('sent message document cards', () => {
  const card = (blockName: string, documentId: string) =>
    `<m-document-card>${JSON.stringify({ documentId, documentName: 'Lunch?', blockName })}</m-document-card>`;

  it('renders a form card as a card whatever the viewer’s forms flag, while other cards stay mentions until static cards roll out', () => {
    const rendered = render(() => (
      <StaticMarkdownContext>
        <ChatMessageMarkdown
          text={`${card('form', 'form-1')}\n\n${card('md', 'document-1')}`}
          generating={() => false}
        />
      </StaticMarkdownContext>
    ));
    expect(
      rendered.container
        .querySelector('[data-card="form"]')
        ?.getAttribute('data-card-id')
    ).toBe('form-1');
    expect(rendered.container.querySelector('[data-card="md"]')).toBeNull();
    expect(
      rendered.container.querySelector('[data-mention="md"]')
    ).toBeTruthy();
    rendered.unmount();
  });
});

describe('static agent session previews', () => {
  it('updates a preview without remounting its query on every result', async () => {
    const [label, setLabel] = createSignal('Loading session');
    agentPreview.label = label;
    agentPreview.mounted.mockClear();
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown
          markdown='<m-agent-session-mention>{"id":"session-1","label":"Session"}</m-agent-session-mention>'
          singleLine
        />
      </StaticMarkdownContext>
    ));
    // Let the asynchronous citation pass finish its initial render too.
    await waitFor(() => {
      expect(rendered.container.textContent).toContain('Loading session');
    });
    const preview = rendered.container.querySelector('[data-session-preview]');
    const mounts = agentPreview.mounted.mock.calls.length;

    setLabel('Loaded session');
    expect(rendered.container.textContent).toContain('Loaded session');
    expect(rendered.container.querySelector('[data-session-preview]')).toBe(
      preview
    );
    expect(agentPreview.mounted).toHaveBeenCalledTimes(mounts);
    rendered.unmount();
  });
});

describe('display-only markdown previews', () => {
  it('keeps formatted message text and mention names outside the inert subtree', () => {
    const [markdown, setMarkdown] = createSignal(
      'Review **the plan** with <m-document-mention>{"documentId":"plan-1","documentName":"Launch plan","blockName":"md","blockParams":{}}</m-document-mention>'
    );
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown inert markdown={markdown()} singleLine />
      </StaticMarkdownContext>
    ));

    const accessibleText = rendered.getByText(
      'Review the plan with Launch plan'
    );
    expect(accessibleText.closest('[inert], [aria-hidden="true"]')).toBeNull();

    setMarkdown('Updated **plan**');
    expect(rendered.queryByText('Review the plan with Launch plan')).toBeNull();
    expect(
      rendered
        .getByText('Updated plan')
        .closest('[inert], [aria-hidden="true"]')
    ).toBeNull();
    rendered.unmount();
  });
});

describe('agent reply pending markers', () => {
  it('shows a running agent reply as the working line and keeps other placeholders', () => {
    const pending = composeAgentChatReply({
      sessionId: '00000000-0000-4000-8000-00000000f01d',
      link: false,
      body: { kind: 'pending' },
    });
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown
          markdown={`${pending}\n\nAlso <m-await>{"awaitId":"db","text":"Creating database…","inline":true}</m-await>`}
        />
      </StaticMarkdownContext>
    ));
    expect(rendered.getByRole('status').textContent).toContain('Thinking');
    expect(rendered.queryByText(PENDING_REPLY_TEXT)).toBeNull();
    expect(rendered.getByText('Creating database…')).toBeTruthy();
    rendered.unmount();
  });
});

describe('static pull request mentions', () => {
  it.each([
    [
      'a Macro id',
      '<m-pr-mention>{"id":"foreign-1","label":"macro-inc/macro#7956"}</m-pr-mention>',
      'foreign-1',
    ],
    [
      'a GitHub URL',
      '<m-pr-mention>{"url":"https://github.com/macro-inc/macro/pull/7956","label":""}</m-pr-mention>',
      'https://github.com/macro-inc/macro/pull/7956',
    ],
  ])('renders a PR chip from %s', (_, markdown, target) => {
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown markdown={markdown} target="internal" lazy={false} />
      </StaticMarkdownContext>
    ));
    expect(
      rendered.container
        .querySelector('[data-pr-chip]')
        ?.getAttribute('data-pr-chip')
    ).toBe(target);
    rendered.unmount();
  });
});

describe('static markdown citations', () => {
  it('keeps the rendered DOM for markdown without citations', async () => {
    vi.mocked(replaceCitations).mockClear();
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown markdown="plain **reply**" lazy={false} />
      </StaticMarkdownContext>
    ));
    const paragraph = rendered.container.querySelector('p');
    expect(paragraph?.textContent).toBe('plain reply');

    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(rendered.container.querySelector('p')).toBe(paragraph);
    expect(replaceCitations).not.toHaveBeenCalled();
    rendered.unmount();
  });

  it('ignores a citation lookup that finishes after newer markdown', async () => {
    const lookups = new Map<string, (content: string) => void>();
    vi.mocked(replaceCitations).mockImplementation(
      (input) =>
        new Promise((resolve) => {
          lookups.set(input, resolve);
        })
    );
    const [markdown, setMarkdown] = createSignal('first [[old]]');
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown markdown={markdown()} lazy={false} />
      </StaticMarkdownContext>
    ));
    setMarkdown('second [[new]]');

    lookups.get('second [[new]]')?.('second resolved');
    await waitFor(() => {
      expect(rendered.container.textContent).toBe('second resolved');
    });
    lookups.get('first [[old]]')?.('first resolved');
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(rendered.container.textContent).toBe('second resolved');
    vi.mocked(replaceCitations).mockReset();
    rendered.unmount();
  });
});

describe('static markdown ordered lists', () => {
  it('keeps a non-1 start on the rendered list', () => {
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown markdown="6. Reply to item six" lazy={false} />
      </StaticMarkdownContext>
    ));
    const list = rendered.container.querySelector('ol');
    expect(list?.getAttribute('start')).toBe('6');
    expect(list?.style.counterReset).toBe('static-md-counter-1 5');
    rendered.unmount();
  });

  it('previews an account manager card as text in a single line', () => {
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown
          markdown='<m-account-manager-request>{"id":"019a4f2e-7c1b-7d3a-9e2f-3b1c8d5a6f70"}</m-account-manager-request>'
          singleLine
        />
      </StaticMarkdownContext>
    ));

    expect(rendered.container.textContent).toBe('Account manager request');
    expect(rendered.queryByRole('button')).toBeNull();
  });
});

describe('saved task lists', () => {
  // The editor saves every list as `task-list`, TaskListNode's type.
  const text = (value: string) => ({
    type: 'text',
    version: 1,
    text: value,
    format: 0,
    style: '',
    mode: 'normal',
    detail: 0,
  });
  const item = (value: string, children: unknown[] = []) => ({
    type: 'listitem',
    version: 1,
    value: 1,
    checked: undefined,
    direction: null,
    format: '',
    indent: 0,
    children: [text(value), ...children],
  });
  const taskList = (
    listType: 'bullet' | 'number' | 'check',
    children: unknown[]
  ) => ({
    type: 'task-list',
    version: 1,
    listType,
    start: 1,
    tag: listType === 'number' ? 'ol' : 'ul',
    direction: null,
    format: '',
    indent: 0,
    children,
  });
  const saved = (...children: unknown[]) =>
    JSON.stringify({
      root: {
        type: 'root',
        version: 1,
        direction: null,
        format: '',
        indent: 0,
        children,
      },
    });

  it.each([
    ['bullet', 'ul'],
    ['number', 'ol'],
    ['check', 'ul'],
  ] as const)('renders a %s task list as a list', (listType, tag) => {
    const view = render(() => (
      <StaticMarkdownContext lazy={false}>
        <StaticLexical
          serializedState={saved(
            taskList(listType, [item('One'), item('Two')])
          )}
        />
      </StaticMarkdownContext>
    ));
    const list = view.container.querySelector(tag);
    expect(
      [...(list?.querySelectorAll('li') ?? [])].map((li) => li.textContent)
    ).toEqual(['One', 'Two']);
    view.unmount();
  });

  it('renders a task list nested in an item', () => {
    const view = render(() => (
      <StaticMarkdownContext lazy={false}>
        <StaticLexical
          serializedState={saved(
            taskList('bullet', [
              item('Outer', [taskList('number', [item('Inner')])]),
            ])
          )}
        />
      </StaticMarkdownContext>
    ));
    expect(view.container.querySelector('ul li ol li')?.textContent).toBe(
      'Inner'
    );
    view.unmount();
  });
});

describe('saved links a link may not open', () => {
  // Saved Lexical JSON reaches the renderer without the Markdown importer.
  const savedLink = (url: string) =>
    JSON.stringify({
      root: {
        type: 'root',
        version: 1,
        direction: null,
        format: '',
        indent: 0,
        children: [
          {
            type: 'paragraph',
            version: 1,
            direction: null,
            format: '',
            indent: 0,
            textFormat: 0,
            textStyle: '',
            children: [
              {
                type: 'link',
                version: 1,
                url,
                rel: null,
                target: null,
                title: null,
                direction: null,
                format: '',
                indent: 0,
                children: [
                  {
                    type: 'text',
                    version: 1,
                    text: 'the notes',
                    format: 0,
                    style: '',
                    mode: 'normal',
                    detail: 0,
                  },
                ],
              },
            ],
          },
        ],
      },
    });

  it.each([
    'javascript:alert(1)',
    ' JavaScript:alert(1)',
    'java\tscript:alert(1)',
    'data:text/html,<script>alert(1)</script>',
  ])('renders a link to %j as text that opens nothing', (url) => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    const view = render(() => (
      <StaticMarkdownContext lazy={false}>
        <StaticLexical serializedState={savedLink(url)} />
      </StaticMarkdownContext>
    ));

    const text = view.getByText('the notes');
    expect(view.container.querySelector('a')).toBeNull();
    text.click();
    text.dispatchEvent(
      new MouseEvent('click', { bubbles: true, ctrlKey: true })
    );
    expect(open).not.toHaveBeenCalled();
    view.unmount();
    open.mockRestore();
  });

  it('renders a web link as a link', () => {
    const view = render(() => (
      <StaticMarkdownContext lazy={false}>
        <StaticLexical serializedState={savedLink('https://example.com/a')} />
      </StaticMarkdownContext>
    ));
    expect(view.getByText('the notes').closest('a')?.getAttribute('href')).toBe(
      'https://example.com/a'
    );
    view.unmount();
  });
});

describe('StaticMarkdown GitHub details', () => {
  it('renders a collapsed section whose summary opens it', async () => {
    const view = render(() => (
      <StaticMarkdownContext lazy={false}>
        <StaticMarkdown
          markdown={
            '<details>\n<summary>**Prompt for AI Agents**</summary>\n\nHidden body\n\n```\nfix it\n```\n\n</details>'
          }
          target="internal"
        />
      </StaticMarkdownContext>
    ));

    const summary = await view.findByText('Prompt for AI Agents');
    const details = summary.closest('details');
    expect(details?.open).toBe(false);
    expect(summary.closest('summary')).not.toBeNull();
    expect(details?.textContent).toContain('Hidden body');
    expect(details?.querySelector('pre')).not.toBeNull();
    expect(view.container.textContent).not.toContain('<details>');

    summary.closest('summary')?.click();
    await waitFor(() => expect(details?.open).toBe(true));
  });
});

describe('sectioned static markdown', () => {
  const REPLY = [
    'An intro paragraph with **bold** and `code`.',
    '',
    '## Design',
    '',
    '- one',
    '- two',
    '',
    '1. first',
    '2. second',
    '',
    '```rust',
    'fn main() {',
    '    println!("hi");',
    '}',
    '```',
    '',
    '> A quote.',
    '',
    '| a | b |',
    '| - | - |',
    '| 1 | 2 |',
    '',
    '### Closing',
    '',
    'The last paragraph.',
  ].join('\n');

  const SAMPLES = [
    REPLY,
    'Here is the log:\n\n<details><summary>Build output</summary>\n\n```\nerror ...\n```\n\n</details>\n\n## After',
    'Intro.\n\n<details>\n<summary>More</summary>\n\n## Inside\n\ntext\n</details>\n\n## After',
    'Intro.\n\n<blockquote>\n\n## H\n\ntext\n</blockquote>\n\n## After',
    '- item\n\n    ```bash\n    x\n\n```\n\nafter\n\n## H',
    '```npm i```\n\n```py\nx\n\n# c\n```\n\n# H',
    '\n## Plan\n\nText.\n\n```ts\nconst a = 1;\n```',
    'Math:\n\n$$\nx^2\n\n# y\n$$\n\n# After',
  ];

  it('renders the same DOM as rendering the markdown whole', () => {
    for (const sample of SAMPLES) {
      const whole = render(() => (
        <StaticMarkdownContext>
          <StaticMarkdown markdown={sample} lazy={false} />
        </StaticMarkdownContext>
      ));
      const sectioned = render(() => (
        <StaticMarkdownContext>
          <StaticMarkdown sections markdown={sample} lazy={false} />
        </StaticMarkdownContext>
      ));
      expect(sectioned.container.innerHTML, sample).toBe(
        whole.container.innerHTML
      );
      whole.unmount();
      sectioned.unmount();
    }
  });

  it('keeps the sections a streamed reply has finished as they were', () => {
    const [markdown, setMarkdown] = createSignal(
      `${REPLY.split('### Closing')[0]}### Closing\n\nThe last`
    );
    const rendered = render(() => (
      <StaticMarkdownContext>
        <StaticMarkdown sections markdown={markdown()} lazy={false} />
      </StaticMarkdownContext>
    ));
    const heading = rendered.container.querySelector('h2');
    const code = rendered.container.querySelector('code');
    expect(heading?.textContent).toBe('Design');

    setMarkdown(REPLY);

    expect(rendered.container.querySelector('h2')).toBe(heading);
    expect(rendered.container.querySelector('code')).toBe(code);
    expect(rendered.container.textContent).toContain('The last paragraph.');
    rendered.unmount();
  });
});

describe('GitHub images in static markdown', () => {
  const A = 'https://example.com/a.png';
  const B = 'https://example.com/b.png';

  it('renders images in the sentence, inside their link and in table cells', () => {
    const markdown = normalizeGithubMarkdown(
      [
        `Status ![ok](${A}) done`,
        '',
        `[![Linked](${B})](https://example.com/target)`,
        '',
        '| Before | After |',
        '| --- | --- |',
        `| ![before](${A}) | ![after](${B}) |`,
      ].join('\n')
    );
    const rendered = render(() => (
      <StaticMarkdownContext>
        <MarkdownImageSourceContext.Provider
          value={(url) => ({ src: url, credentials: false })}
        >
          <StaticMarkdown markdown={markdown} target="internal" lazy={false} />
        </MarkdownImageSourceContext.Provider>
      </StaticMarkdownContext>
    ));
    const [inline, linked, ...cells] = [
      ...rendered.container.querySelectorAll('img'),
    ];
    expect(inline?.closest('p')?.textContent).toContain('Status');
    expect(inline?.closest('a')).toBeNull();
    expect(linked?.closest('a')?.getAttribute('href')).toBe(
      'https://example.com/target'
    );
    expect(cells.map((image) => image.closest('td') !== null)).toEqual([
      true,
      true,
    ]);
    rendered.unmount();
  });

  it('renders an image beside list item text in the line, and one alone as a block', () => {
    const markdown = normalizeGithubMarkdown(
      [`- Fixed ![beside](${A}) here`, `- Shot:`, `  ![alone](${B})`].join('\n')
    );
    const rendered = render(() => (
      <StaticMarkdownContext>
        <MarkdownImageSourceContext.Provider
          value={(url) => ({ src: url, credentials: false })}
        >
          <StaticMarkdown markdown={markdown} target="internal" lazy={false} />
        </MarkdownImageSourceContext.Provider>
      </StaticMarkdownContext>
    ));
    const boxes = [...rendered.container.querySelectorAll('img')].map(
      (image) =>
        image.closest('[data-image-frame]')?.parentElement?.className ?? ''
    );
    expect(boxes.map((box) => box.includes('inline-grid'))).toEqual([
      true,
      false,
    ]);
    rendered.unmount();
  });
});
