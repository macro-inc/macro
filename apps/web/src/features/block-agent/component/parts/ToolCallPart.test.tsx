/**
 * @vitest-environment jsdom
 */

import type { MessagePart } from '@service-agent-fold/generated/types';
import type { ExecutionRecord } from '@service-agent-harness/generated/schemas';
import { render } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ToolCallContext } from './shared';
import { ToolCallPart } from './ToolCallPart';

const codeQuery = vi.hoisted(() => ({
  record: undefined as ExecutionRecord | undefined,
  read: vi.fn(),
}));
vi.mock('@queries/agent-session/code-execution', () => ({
  useAgentCodeExecutionQuery: (
    session: () => string,
    execution: () => string | undefined
  ) => {
    codeQuery.read(session(), execution());
    return {
      isSuccess: true,
      isPending: false,
      isError: false,
      get data() {
        return codeQuery.record;
      },
    };
  },
}));

vi.mock('../../views/PresentedReviewPart', () => ({
  PresentedReviewPart: (props: { sessionId: string; reviewId: string }) => (
    <div
      data-testid="persisted-review"
      data-session={props.sessionId}
      data-review={props.reviewId}
    />
  ),
}));

// Rich renderers own their result controls; this test verifies dispatch and
// context without mounting their split-layout and query dependencies.
vi.mock('@core/component/AI/component/tool/handler', () => ({
  hasToolRenderer: (name: string) => name !== 'ListSkills',
  RenderTool: (props: {
    name: string;
    json: unknown;
    response?: { json: unknown };
    error?: string;
    stopped?: boolean;
    isComplete: boolean;
    renderContext: {
      renderContext: { grouped?: boolean; isStreaming: boolean };
    };
  }) => (
    <div
      data-testid="macro-tool"
      data-response={JSON.stringify(props.response?.json)}
      data-error={props.error}
      data-stopped={String(props.stopped ?? false)}
      data-complete={String(props.isComplete)}
      data-grouped={String(props.renderContext.renderContext.grouped)}
      data-streaming={String(props.renderContext.renderContext.isStreaming)}
    >
      {props.name}
    </div>
  ),
}));

vi.mock('@app/features/dynamic-ui/DashboardToolView.lazy', () => ({
  DashboardToolView: (props: { view: unknown; pending?: boolean }) => (
    <div data-testid="dashboard-view" data-pending={props.pending}>
      {JSON.stringify(props.view)}
    </div>
  ),
}));

// The blocked card reads the session's permissions through the query client;
// a marker carrying the refused operations is enough here.
vi.mock('@app/features/agent-permissions', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/features/agent-permissions')>()),
  BlockedPermissionsNotice: (props: {
    operations: readonly { service: string; operation: string }[];
  }) => (
    <div data-testid="blocked-by-permissions">
      {props.operations
        .map((operation) => `${operation.service}.${operation.operation}`)
        .join(',')}
    </div>
  ),
}));

// The entity link a finished email's outcome carries needs the query client
// and the split layout; a marker carrying the id is enough here.
vi.mock('@core/component/ItemPreview', () => ({
  ItemPreview: (props: { id: string; type: string }) => (
    <span
      data-id={props.id}
      data-testid="item-preview"
      data-type={props.type}
    />
  ),
}));

// Markdown rendering pulls in the Lexical editor; the nested transcript's
// prose is a marker here.
vi.mock('./TextPart', () => ({
  TextPart: (props: { text: string }) => (
    <p data-testid="text-part">{props.text}</p>
  ),
}));

// The ui primitives are mocked (the AssistantMessageParts.test.tsx idiom):
// ToolCard pulls in kobalte + svg sprites and PierreDiff pulls in the diff
// engine — the layer under test here is the per-kind card components and the
// dispatcher's routing/common-derivation, which render for real.
vi.mock('../../ui', async () => ({
  ...(await import('../../ui/types')),
  ToolCard: (props: {
    title: JSX.Element;
    subtitle?: string;
    trailing?: JSX.Element;
    status: string;
    muted?: boolean;
    hasContent?: boolean;
    children?: JSX.Element;
  }) => (
    <div
      data-muted={String(props.muted ?? false)}
      data-status={props.status}
      data-expandable={String(props.hasContent ?? 'children' in props)}
      data-testid="tool-card"
    >
      <span data-testid="title">{props.title}</span>
      <span data-testid="subtitle">{props.subtitle}</span>
      <span data-testid="trailing">{props.trailing}</span>
      <div data-testid="body">{props.children}</div>
    </div>
  ),
  DiffChanges: (props: { additions: number; deletions: number }) => (
    <span data-testid="diff-changes">
      +{props.additions} −{props.deletions}
    </span>
  ),
  PierreDiff: (props: { diffs: { path: string }[] }) => (
    <div data-testid="pierre-diff">
      {props.diffs.map((diff) => diff.path).join(',')}
    </div>
  ),
  FoldedTerminal: (props: { output: string }) => (
    <pre data-testid="terminal">{props.output}</pre>
  ),
  FoldedOutput: (props: { text: string }) => (
    <pre data-testid="output">{props.text}</pre>
  ),
  FoldedPathList: (props: { paths: string[] }) => (
    <div data-testid="path-list">{props.paths.join(',')}</div>
  ),
  Thought: (props: { text: string; active?: boolean }) => (
    <div data-active={String(props.active ?? false)} data-testid="thought">
      {props.text}
    </div>
  ),
}));

type ToolUsePart = Extract<MessagePart, { kind: 'tool_use' }>;

/** Where a part sits in a turn that is (or is not) still running. */
const context = (inFlight: boolean): ToolCallContext => ({
  sessionId: 'session',
  messageId: 'session:0:agent',
  partIndex: 0,
  inFlight,
  followedBy: () => false,
});

function toolUse(
  detail: ToolUsePart['detail'],
  overrides?: Partial<Omit<ToolUsePart, 'name'>> & { name?: string }
): ToolUsePart {
  const { name, ...rest } = overrides ?? {};
  return {
    kind: 'tool_use',
    id: 'call-1',
    name: { kind: 'native', name: name ?? 'Tool' },
    status: 'completed',
    detail,
    ...rest,
  };
}

describe('ToolCallPart routing', () => {
  it('renders a terminal call with the command as subtitle and output body', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'terminal',
            command: 'cargo test -p agent_fold',
            output: 'running 14 tests',
            exitCode: 0,
          },
          { name: 'Bash' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('title').textContent).toBe('Bash');
    expect(rendered.getByTestId('subtitle').textContent).toBe(
      'cargo test -p agent_fold'
    );
    expect(rendered.getByTestId('body').textContent).toContain(
      'running 14 tests'
    );
  });

  it('shows an MCP tool by its own name without the server label', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={{
          ...toolUse({
            kind: 'other',
            acpKind: 'other',
            output: null,
            input: null,
            result: null,
            error: null,
          }),
          name: { kind: 'mcp', server: 'deepwiki', tool: 'ask' },
        }}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('title').textContent).toBe('ask');
    expect(rendered.getAllByTestId('subtitle')[0]?.textContent).toBe('');
  });

  it('reuses a known renderer for calls from the explicit Macro MCP server', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={{
          ...toolUse({
            kind: 'other',
            acpKind: 'other',
            output: null,
            input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
            result: { content: { text: 'Q3 plan' }, comments: [] },
            error: null,
          }),
          name: { kind: 'mcp', server: 'macro', tool: 'ReadContent' },
        }}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('macro-tool').textContent).toBe('ReadContent');
    expect(rendered.queryByTestId('tool-card')).toBeNull();
  });

  it('shows a failed MCP call as a plain row without a disclosure', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={{
          ...toolUse(
            {
              kind: 'other',
              acpKind: 'other',
              output: null,
              input: {},
              result: null,
              error: 'user declined',
            },
            { status: 'failed' }
          ),
          name: { kind: 'mcp', server: 'ops', tool: 'deploy' },
        }}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card').dataset.status).toBe('failed');
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getAllByTestId('subtitle')[0]?.textContent).toBe('');
    expect(rendered.getByTestId('trailing').textContent).toBe('');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });

  it('does not select a Macro renderer for an external server with the same tool name', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={{
          ...toolUse({
            kind: 'other',
            acpKind: 'other',
            output: null,
            error: null,
            input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
            result: { content: { text: 'Q3 plan' }, comments: [] },
          }),
          name: { kind: 'mcp', server: 'external', tool: 'ReadContent' },
        }}
        context={context(false)}
      />
    ));
    expect(rendered.queryByTestId('macro-tool')).toBeNull();
    expect(rendered.getAllByTestId('subtitle')[0]?.textContent).toBe('');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });

  it('keeps malformed Macro MCP results hidden instead of exposing JSON', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={{
          ...toolUse({
            kind: 'other',
            acpKind: 'other',
            output: null,
            error: null,
            input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
            result: { unexpected: 'payload' },
          }),
          name: { kind: 'mcp', server: 'macro', tool: 'ReadContent' },
        }}
        context={context(false)}
      />
    ));
    expect(rendered.queryByTestId('macro-tool')).toBeNull();
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });

  it('updates a generic Macro MCP result without remounting its existing renderer', () => {
    const call = (text: string): ToolUsePart => ({
      ...toolUse({
        kind: 'other',
        acpKind: 'other',
        output: null,
        error: null,
        input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
        result: { content: { text }, comments: [] },
      }),
      name: { kind: 'mcp', server: 'macro', tool: 'ReadContent' },
    });
    const [part, setPart] = createSignal(call('First result'));
    const rendered = render(() => (
      <ToolCallPart part={part()} context={context(false)} />
    ));
    const result = rendered.getByTestId('macro-tool');
    setPart(call('Updated result'));
    expect(rendered.getByTestId('macro-tool')).toBe(result);
    expect(JSON.parse(result.dataset.response ?? '')).toEqual({
      content: { text: 'Updated result' },
      comments: [],
    });
    expect(rendered.queryByTestId('tool-card')).toBeNull();
  });

  it('renders an edit with computed +/− counts and the diff body', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse({
          kind: 'edit',
          diffs: [
            {
              path: 'src/a.rs',
              oldText: 'old\nsame\n',
              newText: 'new\nsame\n',
            },
          ],
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('subtitle').textContent).toBe('src/a.rs');
    expect(rendered.getByTestId('diff-changes').textContent).toBe('+1 −1');
    expect(rendered.getByTestId('pierre-diff').textContent).toBe('src/a.rs');
  });

  it('summarizes multi-path reads and lists the paths in the body', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse({ kind: 'read', paths: ['a.rs', 'b.rs'] })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('subtitle').textContent).toBe('2 files');
    expect(rendered.getByTestId('path-list').textContent).toBe('a.rs,b.rs');
  });

  it('keeps unmodeled tool output hidden without a registered renderer', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse({
          kind: 'other',
          acpKind: 'custom_tool',
          output: 'raw result',
          input: null,
          result: null,
          error: null,
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });

  it('routes fetch and think to the plain output card', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse({ kind: 'fetch', output: 'page body' })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('output').textContent).toBe('page body');
    expect(rendered.queryByTestId('exchange')).toBeNull();
  });
});

describe('ToolCallPart Macro tools', () => {
  // A ReadContent call the fold already named and unwrapped.
  const readContent = (overrides?: Partial<Omit<ToolUsePart, 'name'>>) =>
    toolUse(
      {
        kind: 'macro',
        input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
        output: null,
        error: null,
      },
      { name: 'ReadContent', status: 'running', ...overrides }
    );

  it('renders a running Macro tool through its renderer while it runs', () => {
    const rendered = render(() => (
      <ToolCallPart part={readContent()} context={context(true)} />
    ));
    const richTool = rendered.getByTestId('macro-tool');
    expect(richTool.dataset.complete).toBe('false');
    expect(richTool.dataset.streaming).toBe('true');
    expect(richTool.dataset.stopped).toBe('false');
    expect(richTool.dataset.response).toBeUndefined();
    expect(rendered.queryByTestId('tool-card')).toBeNull();
  });

  it('marks a Macro call cut off by the turn as stopped', () => {
    // The turn ended with this call still `running` in the log; it settles
    // and renders through its renderer as stopped, with no response.
    const rendered = render(() => (
      <ToolCallPart part={readContent()} context={context(false)} />
    ));
    const richTool = rendered.getByTestId('macro-tool');
    expect(richTool.dataset.stopped).toBe('true');
    expect(richTool.dataset.complete).toBe('true');
    expect(richTool.dataset.streaming).toBe('false');
  });

  it('withholds the output of a stopped call even when it would render', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={readContent({
          detail: {
            kind: 'macro',
            input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
            output: { content: { text: 'partial' }, comments: [] },
            error: null,
          },
        })}
        context={context(false)}
      />
    ));
    const richTool = rendered.getByTestId('macro-tool');
    expect(richTool.dataset.stopped).toBe('true');
    expect(richTool.dataset.response).toBeUndefined();
  });

  it('reuses the registered result renderer without an outer tool disclosure', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={readContent({
          status: 'completed',
          detail: {
            kind: 'macro',
            input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
            output: { content: { text: 'hi' }, comments: [] },
            error: null,
          },
        })}
        context={context(false)}
      />
    ));
    const richTool = rendered.getByTestId('macro-tool');
    expect(JSON.parse(richTool.dataset.response ?? '')).toEqual({
      content: { text: 'hi' },
      comments: [],
    });
    expect(richTool.dataset.grouped).toBe('true');
    expect(richTool.dataset.streaming).toBe('false');
    expect(rendered.queryByTestId('tool-card')).toBeNull();
  });

  it('keeps an unknown Macro tool on a labelled card', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'macro',
            input: { anything: 1 },
            output: { result: 'ok' },
            error: null,
          },
          { name: 'BrandNewTool' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('title').textContent).toBe('BrandNewTool');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });

  it('preserves a completed call whose output does not fit the tool schema', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={readContent({
          status: 'completed',
          detail: {
            kind: 'macro',
            input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
            output: { unexpected: true },
            error: null,
          },
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getByTestId('trailing').textContent).toBe('');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
  });

  it('keeps a known tool whose arguments do not fit its schema on the card', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={readContent({
          detail: {
            kind: 'macro',
            input: { documentId: 'not-a-uuid' },
            output: null,
            error: null,
          },
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card')).not.toBeNull();
  });

  it('shows a failed Macro tool through its renderer with the reason and no result', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'macro',
            input: { limit: 5 },
            output: 'Failed to list entities: permission denied',
            error: 'Failed to list entities: permission denied',
          },
          { name: 'ListEntities', status: 'failed' }
        )}
        context={context(false)}
      />
    ));
    const richTool = rendered.getByTestId('macro-tool');
    expect(richTool.textContent).toBe('ListEntities');
    expect(richTool.dataset.error).toBe(
      'Failed to list entities: permission denied'
    );
    expect(richTool.dataset.response).toBeUndefined();
    expect(rendered.queryByTestId('tool-card')).toBeNull();
  });

  it('treats a result that reports no success as a failure with its message', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'macro',
            input: {
              documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46',
              documentName: 'Plan',
            },
            output: {
              success: false,
              documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46',
              message: 'Only the owner can rename',
            },
            error: null,
          },
          { name: 'RenameDocument' }
        )}
        context={context(false)}
      />
    ));
    const richTool = rendered.getByTestId('macro-tool');
    expect(richTool.dataset.error).toBe('Only the owner can rename');
    expect(richTool.dataset.response).toBeUndefined();
  });

  it('keeps a failed call whose arguments do not fit its schema on the card', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={readContent({
          status: 'failed',
          detail: {
            kind: 'macro',
            input: { documentId: 'not-a-uuid' },
            output: null,
            error: 'not found',
          },
        })}
        context={context(false)}
      />
    ));
    expect(rendered.queryByTestId('macro-tool')).toBeNull();
    expect(rendered.getByTestId('tool-card').dataset.status).toBe('failed');
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getByTestId('trailing').textContent).toBe('');
  });
});

describe('ToolCallPart user tools', () => {
  const email = (
    outcome: Extract<ToolUsePart['detail'], { kind: 'user_tool' }>['outcome']
  ) =>
    toolUse(
      {
        kind: 'user_tool',
        input: {
          subject: 'Q3 plan',
          body: 'Hi Alice',
          to: [{ email: 'alice@example.com', name: 'Alice' }],
        },
        outcome,
      },
      { name: 'SendEmail' }
    );

  it('renders a pending email draft read-only on its own card, never through the chat', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={email({ kind: 'pending' })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('title').textContent).toBe('SendEmail');
    expect(rendered.getByTestId('subtitle').textContent).toBe('Q3 plan');
    expect(rendered.getByTestId('trailing').textContent).toBe('Awaiting you');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('true');
    const body = rendered.getByTestId('body');
    expect(body.textContent).toContain('Alice <alice@example.com>');
    expect(body.textContent).toContain('Q3 plan');
    expect(rendered.getByTestId('text-part').textContent).toBe('Hi Alice');
  });

  it('labels every outcome, and links the thread an email went to', () => {
    const cases: [
      Extract<ToolUsePart['detail'], { kind: 'user_tool' }>['outcome'],
      string,
      string | undefined,
    ][] = [
      [{ kind: 'edited' }, 'Edited', undefined],
      [
        {
          kind: 'sent',
          messageId: '9c4d2c6e-2f3a-4d1e-8b0a-5e6f7a8b9c0d',
          threadId: '1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d',
        },
        'Sent',
        '1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d',
      ],
      [
        {
          kind: 'draft',
          draftId: '7e8f9a0b-1c2d-4e3f-8a9b-0c1d2e3f4a5b',
          threadId: null,
        },
        'Saved as draft',
        undefined,
      ],
      [
        {
          kind: 'draft',
          draftId: '7e8f9a0b-1c2d-4e3f-8a9b-0c1d2e3f4a5b',
          threadId: '1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d',
        },
        'Saved as draft',
        '1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d',
      ],
      [{ kind: 'rejected' }, 'Rejected', undefined],
      [{ kind: 'completed', result: { id: 'evt' } }, 'Done', undefined],
    ];
    for (const [outcome, label, thread] of cases) {
      const rendered = render(() => (
        <ToolCallPart part={email(outcome)} context={context(false)} />
      ));
      const trailing = rendered.getByTestId('trailing');
      expect(trailing.textContent).toContain(label);
      const link = rendered.queryByTestId('item-preview');
      expect(link?.dataset.id).toBe(thread);
      rendered.unmount();
    }
  });

  it('shows an edited body, which arrives as base64url HTML, as its text', () => {
    const html = btoa('<body><p>Hi <b>Alice</b>,</p><p>see plan</p></body>')
      .replace(/\+/g, '-')
      .replace(/\//g, '_');
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'user_tool',
            input: {
              subject: 'Q3 plan',
              body: html,
              to: [{ email: 'alice@example.com' }],
            },
            outcome: { kind: 'edited' },
          },
          { name: 'SendEmail' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.queryByTestId('text-part')).toBeNull();
    expect(rendered.getByTestId('output').textContent).toBe(
      'Hi Alice,see plan'
    );
  });

  it('renders a calendar event draft with when, where and attendees', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'user_tool',
            input: {
              title: 'Q3 sync',
              time: {
                kind: 'timed',
                startsAt: '2026-08-20T17:00:00Z',
                endsAt: '2026-08-20T17:30:00Z',
                timeZone: 'UTC',
              },
              location: 'Room 4',
              attendees: [
                { email: 'alice@example.com' },
                { email: 'bob@example.com', isOptional: true },
              ],
              description: 'Agenda in the doc.',
            },
            outcome: { kind: 'pending' },
          },
          { name: 'CreateCalendarEvent' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('title').textContent).toBe(
      'CreateCalendarEvent'
    );
    expect(rendered.getByTestId('subtitle').textContent).toBe('Q3 sync');
    const body = rendered.getByTestId('body').textContent ?? '';
    expect(body).toContain('Aug 20, 2026');
    expect(body).toContain('Room 4');
    expect(body).toContain('alice@example.com, bob@example.com (optional)');
    expect(rendered.getByTestId('text-part').textContent).toBe(
      'Agenda in the doc.'
    );
  });

  it('keeps a failed user tool on a faded card with the error as body', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={email({ kind: 'failed', message: 'no inbox' })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('true');
    expect(rendered.getByTestId('body').textContent).toBe('no inbox');
    expect(rendered.getByTestId('trailing').textContent).toBe('Failed');
  });

  it('keeps a draft the schema rejects summary-only, with its outcome still labelled', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'user_tool',
            input: { subject: 'no recipients or body' },
            outcome: { kind: 'unrecognized' },
          },
          { name: 'SendEmail' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('trailing').textContent).toBe('Answered');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });

  it('does not add a disclosure for a failed user tool with no recognized draft', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'user_tool',
            input: { privatePayload: 'not a draft' },
            outcome: { kind: 'failed', message: 'Failed to prepare draft' },
          },
          { name: 'SendEmail' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('trailing').textContent).toBe('Failed');
    expect(rendered.getByTestId('tool-card').dataset.expandable).toBe('false');
    expect(rendered.getByTestId('body').textContent).toBe('');
  });
});

describe('ToolCallPart inline results', () => {
  it.each(['native', 'mcp'] as const)(
    'does not route an unrelated %s tool named DisplayResults to the dashboard',
    (kind) => {
      const part = toolUse({
        kind: 'other',
        input: { view: { widgets: [] } },
        result: null,
        output: null,
        error: null,
        acpKind: 'other',
      });
      part.name =
        kind === 'mcp'
          ? { kind, server: 'external', tool: 'DisplayResults' }
          : { kind, name: 'DisplayResults' };
      const rendered = render(() => (
        <ToolCallPart part={part} context={context(false)} />
      ));
      expect(rendered.queryByTestId('dashboard-view')).toBeNull();
      expect(rendered.getByTestId('tool-card').dataset.expandable).toBe(
        'false'
      );
    }
  );

  it('renders the view a view tool returned, without a tool disclosure', () => {
    const view = {
      title: 'Launch checklist',
      widgets: [{ type: 'md' as const, markdown: 'Ship it' }],
    };
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          { kind: 'view', view, error: null },
          { name: 'DisplayResults' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('dashboard-view').textContent).toBe(
      JSON.stringify(view)
    );
    expect(rendered.queryByTestId('tool-card')).toBeNull();
    expect(rendered.queryByTestId('macro-tool')).toBeNull();
  });

  it('waits for a running view tool to return its view', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          { kind: 'view', view: null, error: null },
          { name: 'DisplayResults', status: 'running' }
        )}
        context={context(true)}
      />
    ));
    expect(rendered.getByTestId('dashboard-view').dataset.pending).toBe('true');
    expect(rendered.queryByTestId('tool-card')).toBeNull();
  });
});

describe('ToolCallPart subagents', () => {
  const subagent = (
    overrides?: Partial<Extract<ToolUsePart['detail'], { kind: 'subagent' }>>
  ) =>
    toolUse(
      {
        kind: 'subagent',
        title: 'Add 5+5 with Python',
        agentType: 'general-purpose',
        description: 'Add 5+5 with Python',
        prompt: 'Run python and report the output.',
        background: false,
        children: [
          toolUse(
            {
              kind: 'terminal',
              command: 'python3 -c "print(5+5)"',
              output: '10',
              exitCode: 0,
            },
            { id: 'child', name: 'Bash' }
          ),
        ],
        result: {
          text: 'Output: `10`',
          error: null,
          agentId: 'a1',
          model: 'claude-opus-5[1m]',
          durationMs: 3485,
          tokens: 26077,
          toolUses: 1,
          stats: null,
        },
        ...overrides,
      },
      { name: 'Agent' }
    );

  it('titles the card with the description and nests the children', () => {
    const rendered = render(() => (
      <ToolCallPart part={subagent()} context={context(false)} />
    ));
    const titles = rendered.getAllByTestId('title').map((el) => el.textContent);
    expect(titles).toEqual(['Add 5+5 with Python', 'Bash']);
    expect(rendered.getAllByTestId('subtitle')[0]?.textContent).toBe(
      'general-purpose'
    );
    expect(rendered.getByTestId('terminal').textContent).toBe('10');
    expect(rendered.getByTestId('text-part').textContent).toBe('Output: `10`');
  });

  it('summarizes the result in the trailing slot', () => {
    const rendered = render(() => (
      <ToolCallPart part={subagent()} context={context(false)} />
    ));
    expect(rendered.getAllByTestId('trailing')[0]?.textContent).toBe(
      '1 tool · 3.5s'
    );
  });

  it('preserves a nested tool body while the subagent streams updated children', () => {
    const [part, setPart] = createSignal(subagent({ result: null }));
    const rendered = render(() => (
      <ToolCallPart part={part()} context={context(false)} />
    ));
    const terminal = rendered.getByTestId('terminal');
    setPart(
      subagent({
        children: [
          toolUse(
            {
              kind: 'terminal',
              command: 'python3 -c "print(5+5)"',
              output: '10\nFinished',
              exitCode: 0,
            },
            { id: 'child', name: 'Bash' }
          ),
        ],
      })
    );
    expect(rendered.getByTestId('terminal')).toBe(terminal);
    expect(terminal.textContent).toBe('10\nFinished');
    expect(rendered.getAllByTestId('trailing')[0]?.textContent).toBe(
      '1 tool · 3.5s'
    );
  });

  it('shows the title the fold chose, whatever the harness gave', () => {
    // The fold has already decided the title - description, else the brief's
    // first line, else the tool name - so the card shows it as is.
    const rendered = render(() => (
      <ToolCallPart
        part={subagent({
          title: 'Run python and report the output.',
          description: null,
          agentType: null,
          children: [],
          result: null,
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('title').textContent).toBe(
      'Run python and report the output.'
    );
    expect(rendered.getByTestId('body').textContent).toContain(
      'Run python and report the output.'
    );
  });

  it('shimmers only a trailing child thought while the subagent is live', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'subagent',
            title: 'Add 5+5 with Python',
            agentType: 'general-purpose',
            description: 'Add 5+5 with Python',
            prompt: 'Run python and report the output.',
            background: false,
            children: [
              { kind: 'thought', text: 'already decided' },
              toolUse(
                {
                  kind: 'terminal',
                  command: 'python3 -c "print(5+5)"',
                  output: '10',
                  exitCode: 0,
                },
                { id: 'child', name: 'Bash' }
              ),
              { kind: 'thought', text: 'still weighing this' },
            ],
            result: null,
          },
          { name: 'Agent', status: 'running' }
        )}
        context={{
          sessionId: 'session',
          messageId: 'session:0:agent',
          partIndex: 0,
          inFlight: true,
          followedBy: () => false,
        }}
      />
    ));
    const rows = rendered.getAllByTestId('thought');
    expect(rows.map((el) => el.textContent)).toEqual([
      'already decided',
      'still weighing this',
    ]);
    expect(rows.map((el) => el.dataset.active)).toEqual(['false', 'true']);
  });

  it('shows a failed subagent as a plain row, its error behind the disclosure', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={subagent({
          children: [],
          result: {
            text: null,
            error: 'Subagent failed: boom',
            agentId: null,
            model: null,
            durationMs: null,
            tokens: null,
            toolUses: null,
            stats: null,
          },
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getByTestId('trailing').textContent).toBe('');
    expect(rendered.getByTestId('output').textContent).toBe(
      'Subagent failed: boom'
    );
  });
});

describe('ToolCallPart settling', () => {
  const running = () =>
    toolUse(
      { kind: 'terminal', command: 'cargo test', output: null, exitCode: null },
      { name: 'Bash', status: 'running' }
    );

  it('keeps a running call active while its turn is live', () => {
    const rendered = render(() => (
      <ToolCallPart part={running()} context={context(true)} />
    ));
    expect(rendered.getByTestId('tool-card').dataset.status).toBe('running');
  });

  it('settles a running call once its turn is over, without calling it failed', () => {
    const rendered = render(() => (
      <ToolCallPart part={running()} context={context(false)} />
    ));
    expect(rendered.getByTestId('tool-card').dataset.status).toBe('completed');
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getByTestId('trailing').textContent).toBe('Stopped');
  });

  it('settles a subagent and its nested children with the turn', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'subagent',
            title: 'Add 5+5 with Python',
            agentType: 'general-purpose',
            description: 'Add 5+5 with Python',
            prompt: 'Run python and report the output.',
            background: false,
            children: [
              toolUse(
                {
                  kind: 'terminal',
                  command: 'python3 -c "print(5+5)"',
                  output: null,
                  exitCode: null,
                },
                { id: 'child', name: 'Bash', status: 'running' }
              ),
              { kind: 'thought', text: 'still weighing this' },
            ],
            result: null,
          },
          { name: 'Agent', status: 'running' }
        )}
        context={context(false)}
      />
    ));
    expect(
      rendered.getAllByTestId('tool-card').map((el) => el.dataset.status)
    ).toEqual(['completed', 'completed']);
    expect(rendered.getByTestId('thought').dataset.active).toBe('false');
  });
});

describe('ToolCallPart failed treatment', () => {
  it('keeps the failure in the status but shows the row like any other', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          { kind: 'terminal', command: 'x', output: null, exitCode: 1 },
          { status: 'failed' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('tool-card').dataset.status).toBe('failed');
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getByTestId('trailing').textContent).toBe('');
  });

  it('a failed edit shows neither Failed nor the +/− badge', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'edit',
            diffs: [{ path: 'src/a.rs', oldText: 'a', newText: 'b' }],
          },
          { status: 'failed' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('trailing').textContent).toBe('');
    expect(rendered.queryByTestId('diff-changes')).toBeNull();
  });
});

describe('ToolCallPart result summaries', () => {
  it.each([
    {
      name: 'MoveToProject',
      input: {
        entityType: 'document',
        entityId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46',
      },
      output: { success: false, message: 'Denied' },
      reason: 'Denied',
    },
  ])(
    'shows a validated $name response failure even if the call completed',
    ({ name, input, output, reason }) => {
      const rendered = render(() => (
        <ToolCallPart
          part={toolUse(
            { kind: 'macro', input, output, error: null },
            { name }
          )}
          context={context(false)}
        />
      ));
      const richTool = rendered.getByTestId('macro-tool');
      expect(richTool.dataset.error).toBe(reason);
      expect(richTool.dataset.response).toBeUndefined();
      expect(rendered.queryByTestId('tool-card')).toBeNull();
    }
  );

  it('updates a mounted terminal body when a streamed response replaces the part', () => {
    const [part, setPart] = createSignal(
      toolUse(
        {
          kind: 'terminal',
          command: 'bun run check',
          output: 'Checking…',
          exitCode: null,
        },
        { status: 'running' }
      )
    );
    const rendered = render(() => (
      <ToolCallPart part={part()} context={context(true)} />
    ));
    const body = rendered.getByTestId('terminal');
    setPart(
      toolUse({
        kind: 'terminal',
        command: 'bun run check',
        output: 'All checks passed',
        exitCode: 0,
      })
    );
    expect(rendered.getByTestId('terminal')).toBe(body);
    expect(body.textContent).toBe('All checks passed');
    expect(rendered.getByTestId('tool-card').dataset.status).toBe('completed');
  });

  it('keeps a reported terminal exit failure in the output, not on the row', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse({
          kind: 'terminal',
          command: 'false',
          output: '',
          exitCode: 1,
        })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('trailing').textContent).toBe('');
    expect(rendered.getByTestId('tool-card').dataset.muted).toBe('false');
    expect(rendered.getByTestId('terminal')).toBeTruthy();
  });

  it('names completed file reads once and keeps the path available in the body', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse({ kind: 'read', paths: ['docs/launch.md'] })}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('trailing').textContent).toBe('');
    expect(rendered.getByTestId('path-list').textContent).toBe(
      'docs/launch.md'
    );
  });

  it('does not present pending edit diffs as completed changes', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'edit',
            diffs: [{ path: 'a.ts', oldText: 'a', newText: 'b' }],
          },
          { status: 'running' }
        )}
        context={context(true)}
      />
    ));
    expect(rendered.queryByTestId('diff-changes')).toBeNull();
  });

  it.each([0, 1, 3])(
    'counts %i validated results when the tool has no registered renderer',
    (count) => {
      const rendered = render(() => (
        <ToolCallPart
          part={toolUse(
            {
              kind: 'macro',
              input: {},
              output: {
                results: Array.from({ length: count }, () => ({
                  documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46',
                  name: 'Launch checklist',
                })),
              },
              error: null,
            },
            { name: 'ListSkills' }
          )}
          context={context(false)}
        />
      ));
      expect(rendered.queryByTestId('macro-tool')).toBeNull();
      expect(rendered.getByTestId('trailing').textContent).toBe(
        `${count} ${count === 1 ? 'result' : 'results'}`
      );
    }
  );

  it('does not infer a result count from an invalid Macro response', () => {
    const rendered = render(() => (
      <ToolCallPart
        part={toolUse(
          {
            kind: 'macro',
            input: { name: 'launch checklist' },
            output: { results: ['a', 'b', 'c'] },
            error: null,
          },
          { name: 'SearchSkills' }
        )}
        context={context(false)}
      />
    ));
    expect(rendered.getByTestId('trailing').textContent).toBe('');
  });
});

describe('generated image dispatch', () => {
  it.each([
    ['native', 'staticFile'],
    ['mcp', 'staticFile'],
    ['native', 'document'],
    ['mcp', 'document'],
  ] as const)(
    'uses the image result renderer for %s calls with %s images outside group chrome',
    (kind, storage) => {
      const input = { prompt: 'A frog under a leaf' };
      const output =
        storage === 'document'
          ? {
              documentId: '01a0eecf-1162-7bea-9ba9-925769372a8a',
              fileName: 'frog.png',
              mimeType: 'image/png',
              sizeBytes: 132421,
            }
          : {
              staticFileId: '01a0eecf-1162-7bea-9ba9-925769372a8a',
              url: 'https://static.example/file/01a0eecf-1162-7bea-9ba9-925769372a8a',
              mimeType: 'image/png',
              sizeBytes: 132421,
            };
      const part: ToolUsePart = {
        kind: 'tool_use',
        id: 'image-call',
        status: 'completed',
        name:
          kind === 'native'
            ? { kind, name: 'GenerateImage' }
            : { kind, server: 'macro', tool: 'GenerateImage' },
        detail:
          kind === 'native'
            ? { kind: 'macro', input, output, error: null }
            : {
                kind: 'other',
                acpKind: 'other',
                input,
                output: null,
                result: output,
                error: null,
              },
      };
      const view = render(() => (
        <ToolCallPart part={part} context={context(false)} />
      ));
      const image = view.getByTestId('macro-tool');
      expect(image.textContent).toBe('GenerateImage');
      expect(image.dataset.grouped).toBe('false');
      expect(JSON.parse(image.dataset.response ?? '')).toEqual(output);
      expect(view.queryByTestId('dashboard-view')).toBeNull();
      expect(view.queryByTestId('tool-card')).toBeNull();
    }
  );
});

describe('coding agent dispatch', () => {
  it.each(['native', 'mcp'] as const)(
    'uses the session result renderer for %s calls outside group chrome',
    (kind) => {
      const input = {
        agent_id: '0195d721-1730-7cda-a72e-855bec53411f',
        prompt: 'Fix the editor layout',
      };
      const output = {
        agent_session_id: '0195d721-1730-7cda-a72e-855bec53411e',
        agent_id: input.agent_id,
        agent_name: 'Frontend coder',
      };
      const part: ToolUsePart = {
        kind: 'tool_use',
        id: 'dispatch-call',
        status: 'completed',
        name:
          kind === 'native'
            ? { kind, name: 'DispatchCodingAgent' }
            : { kind, server: 'macro', tool: 'DispatchCodingAgent' },
        detail:
          kind === 'native'
            ? { kind: 'macro', input, output, error: null }
            : {
                kind: 'other',
                acpKind: 'other',
                input,
                output: null,
                result: output,
                error: null,
              },
      };
      const view = render(() => (
        <ToolCallPart part={part} context={context(false)} />
      ));
      const dispatched = view.getByTestId('macro-tool');
      expect(dispatched.textContent).toBe('DispatchCodingAgent');
      expect(dispatched.dataset.grouped).toBe('false');
      expect(JSON.parse(dispatched.dataset.response ?? '')).toEqual(output);
      expect(view.queryByTestId('tool-card')).toBeNull();
    }
  );
});

describe('code execution results', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
  });

  const executionId = '019a0000-0000-7000-8000-000000000001';
  const codePart = (server: string): ToolUsePart => ({
    kind: 'tool_use',
    id: 'execute-1',
    status: 'completed',
    name: { kind: 'mcp', server, tool: 'ExecuteCode' },
    detail: {
      kind: 'other',
      acpKind: 'other',
      input: { execution_id: executionId, source: 'return { count: 1 };' },
      result: {
        executionId,
        status: 'failed',
        result: { count: 1 },
        error: null,
      },
      output: null,
      error: null,
    },
  });

  beforeEach(() => {
    codeQuery.read.mockClear();
    codeQuery.record = {
      executionId,
      source: 'return { count: 1 };',
      activity: [],
      activityTruncated: false,
      status: 'failed',
      result: null,
      error: 'Later step failed',
      calls: [
        {
          id: 'call-1',
          name: 'ReadContent',
          input: { documentId: '4a4886d8-9f4b-4f7e-a5a3-3f5c8b6c0e46' },
          output: { content: { text: 'saved contents' }, comments: [] },
          error: null,
          status: 'completed',
          outputOmitted: false,
        },
        {
          id: 'call-3',
          name: 'CreateDocument',
          input: {},
          output: null,
          error: null,
          status: 'unknown',
          outputOmitted: false,
        },
      ],
    };
  });

  it('hides the program and lists its observed steps as rows', () => {
    codeQuery.record = {
      ...codeQuery.record!,
      activity: [
        { id: 1, label: 'Classify content', status: 'completed' },
        { id: 2, label: 'Classify content', status: 'running' },
        { id: 3, label: 'Read documents', status: 'failed' },
      ],
      activityTruncated: true,
    };
    const rendered = render(() => (
      <ToolCallPart
        part={codePart('macro_internal')}
        context={context(false)}
      />
    ));
    expect(rendered.container.textContent).not.toContain(
      'return { count: 1 };'
    );
    expect(rendered.queryByRole('button', { name: /tools/ })).toBeNull();
    const steps = rendered
      .getAllByTestId('tool-card')
      .filter((row) =>
        /Classify content|Read documents/.test(row.textContent ?? '')
      );
    expect(steps).toHaveLength(3);
    expect(steps[0].dataset.status).toBe('completed');
    expect(steps[1].textContent).toContain('Outcome unknown');
    expect(steps[2].dataset.status).toBe('failed');
    expect(rendered.container.textContent).toContain(
      'Only the first 128 steps are listed.'
    );
    expect(rendered.container.textContent).not.toMatch(
      /requests|Workspace activity|API calls/
    );
  });

  it('lists live steps without a group of its own', () => {
    codeQuery.record = {
      ...codeQuery.record!,
      status: 'running',
      error: null,
      calls: [],
      activity: [
        { id: 1, label: 'Browse workspace', status: 'completed' },
        { id: 2, label: 'Search email', status: 'running' },
      ],
    };
    const part = codePart('macro_internal');
    part.status = 'running';
    const rendered = render(() => (
      <ToolCallPart part={part} context={context(true)} />
    ));
    expect(rendered.queryByRole('button')).toBeNull();
    expect(rendered.container.textContent).not.toContain('Workspace activity');
    const rows = rendered.getAllByTestId('tool-card');
    expect(rows).toHaveLength(2);
    expect(rows[0].textContent).toContain('Browse workspace');
    expect(rows[1].textContent).toContain('Search email');
    expect(rows[1].dataset.status).toBe('running');
  });

  it('loads trusted records and keeps custom components after a failed run', () => {
    const part = codePart('macro_internal');
    const rendered = render(() => (
      <ToolCallPart part={part} context={context(false)} />
    ));
    expect(codeQuery.read).toHaveBeenCalledWith('session', executionId);
    // The failure the agent recovered from stays on the step, not the program.
    expect(rendered.container.textContent).not.toContain('Failed');
    expect(rendered.container.textContent).toContain('Outcome unknown');
    expect(rendered.getByTestId('macro-tool').textContent).toBe('ReadContent');
    expect(
      JSON.parse(rendered.getByTestId('macro-tool').dataset.response ?? '')
    ).toEqual({ content: { text: 'saved contents' }, comments: [] });
  });

  it('recovers completed inner results after Stop drops the final receipt', () => {
    const part = codePart('macro_internal');
    part.status = 'failed';
    if (part.detail.kind === 'other') {
      part.detail.result = null;
      part.detail.output = null;
    }
    const rendered = render(() => (
      <ToolCallPart part={part} context={context(false)} />
    ));
    expect(codeQuery.read).toHaveBeenCalledWith('session', executionId);
    expect(rendered.getByTestId('macro-tool').textContent).toBe('ReadContent');
  });

  it('explains unavailable results when an execution ID belongs to another program', () => {
    codeQuery.record = {
      ...codeQuery.record!,
      source: 'return "other program";',
    };
    const rendered = render(() => (
      <ToolCallPart
        part={codePart('macro_internal')}
        context={context(false)}
      />
    ));
    expect(rendered.queryByTestId('macro-tool')).toBeNull();
    expect(rendered.queryByTestId('dashboard-view')).toBeNull();
    expect(rendered.getByRole('status').textContent).toContain(
      'Tool results are unavailable.'
    );
  });

  it('loads the record by the receipt ID when the agent omitted one', () => {
    const part = codePart('macro_internal');
    if (part.detail.kind === 'other') {
      part.detail.input = { source: 'return { count: 1 };' };
    }
    const rendered = render(() => (
      <ToolCallPart part={part} context={context(false)} />
    ));
    expect(codeQuery.read).toHaveBeenCalledWith('session', executionId);
    expect(rendered.getByTestId('macro-tool').textContent).toBe('ReadContent');
  });

  it('loads server-accepted UUIDs with reserved variant bits', () => {
    const id = '35e6f7a8-b9c0-4d1e-2f3a-4b5c6d7e8f90';
    const part = codePart('macro_internal');
    if (part.detail.kind === 'other') {
      part.detail.input = { execution_id: id, source: 'return { count: 1 };' };
      part.detail.result = null;
    }
    codeQuery.record = { ...codeQuery.record!, executionId: id };
    const rendered = render(() => (
      <ToolCallPart part={part} context={context(false)} />
    ));
    expect(codeQuery.read).toHaveBeenCalledWith('session', id);
    expect(rendered.getByTestId('macro-tool').textContent).toBe('ReadContent');
  });

  // JS tools programs (opencode's JavaScript dialect) are gated; their
  // records say so with `language: "js_tools"`.
  const jsToolsSource =
    'await tools.email.delete_label({ path: { id: "old" } })\nreturn null';
  const jsToolsPart = (): ToolUsePart => {
    const part = codePart('macro_internal');
    if (part.detail.kind === 'other') {
      part.detail.input = {
        execution_id: executionId,
        source: jsToolsSource,
        language: 'js_tools',
      };
      part.detail.result = { executionId, status: 'failed', error: null };
    }
    return part;
  };
  const deleteLabel = {
    service: 'email',
    operation: 'delete_label',
    label: 'Delete label',
    group: 'email',
    groupName: 'Email',
    action: 'destroy',
    state: 'never',
    origin: 'group_action',
  } as const;

  it('shows the blocked card for a refused JS tools record', () => {
    codeQuery.record = {
      executionId,
      source: jsToolsSource,
      language: 'js_tools',
      sdkFingerprint: '@opencode/codemode@2.3.2+0123456789ab',
      status: 'failed',
      calls: [],
      activity: [],
      permission: { outcome: 'blocked', operations: [deleteLabel] },
    };
    const rendered = render(() => (
      <ToolCallPart part={jsToolsPart()} context={context(false)} />
    ));
    expect(rendered.getByTestId('blocked-by-permissions').textContent).toBe(
      'email.delete_label'
    );
    expect(rendered.container.textContent).not.toContain(jsToolsSource);
  });

  it('shows a denied JS tools program as a failed row that says Denied', () => {
    codeQuery.record = {
      executionId,
      source: jsToolsSource,
      language: 'js_tools',
      status: 'failed',
      calls: [],
      activity: [],
      permission: {
        outcome: 'declined',
        status: 'denied',
        operations: [{ ...deleteLabel, state: 'ask' }],
      },
    };
    const rendered = render(() => (
      <ToolCallPart part={jsToolsPart()} context={context(false)} />
    ));
    expect(rendered.getByTestId('title').textContent).toBe('Delete email');
    expect(rendered.getByTestId('trailing').textContent).toBe('Denied');
    expect(
      rendered
        .getByTestId('title')
        .closest('[data-status]')
        ?.getAttribute('data-status')
    ).toBe('failed');
    expect(rendered.queryByTestId('blocked-by-permissions')).toBeNull();
  });

  it('does not let an external MCP server select the code-mode record view', () => {
    codeQuery.read.mockClear();
    const rendered = render(() => (
      <ToolCallPart part={codePart('external')} context={context(false)} />
    ));
    expect(codeQuery.read).not.toHaveBeenCalled();
    expect(rendered.queryByTestId('dashboard-view')).toBeNull();
    expect(rendered.getByTestId('title').textContent).toBe('ExecuteCode');
  });
});

describe('ACP review presentations', () => {
  const reviewId = '019a0000-0000-7000-8000-000000000005';
  const part = (
    server = 'macro_internal',
    callId = `review_${reviewId}`
  ): ToolUsePart => ({
    kind: 'tool_use',
    id: callId,
    status: 'completed',
    name: { kind: 'mcp', server, tool: 'PresentReview' },
    detail: {
      kind: 'other',
      acpKind: 'other',
      input: { reviewId, kind: 'email', title: 'Drafts' },
      output: null,
      result: { reviewId, message: 'Presented to the user' },
      error: null,
    },
  });
  it('renders saved reviews immediately while the surrounding agent continues', () => {
    const ctx = context(true);
    const view = render(() => <ToolCallPart part={part()} context={ctx} />);
    const card = view.getByTestId('persisted-review');
    expect(card.dataset.session).toBe(ctx.sessionId);
    expect(card.dataset.review).toBe(reviewId);
  });
  it('does not duplicate the card for the ordinary tool invocation', () => {
    const view = render(() => (
      <ToolCallPart
        part={part('macro_internal', 'ordinary-call')}
        context={context(false)}
      />
    ));
    expect(view.queryByTestId('persisted-review')).toBeNull();
  });
  it('does not accept a presentation from another MCP server', () => {
    const view = render(() => (
      <ToolCallPart part={part('external')} context={context(false)} />
    ));
    expect(view.queryByTestId('persisted-review')).toBeNull();
  });
});

describe('code-mode lookups', () => {
  const lookup = (name: ToolUsePart['name']): ToolUsePart => ({
    kind: 'tool_use',
    id: 'lookup-1',
    status: 'completed',
    name,
    detail: {
      kind: 'other',
      acpKind: 'other',
      input: { query: 'documents' },
      output: null,
      result: { tools: [] },
      error: null,
    },
  });
  it('renders nothing for the agent finding its way around its own tools', () => {
    for (const name of [
      { kind: 'mcp', server: 'macro_internal', tool: 'DescribeCodeTools' },
      { kind: 'mcp', server: 'macro_internal', tool: 'ReadCodeDocs' },
      { kind: 'mcp', server: 'macro', tool: 'SearchTools' },
      { kind: 'native', name: 'LoadTools' },
    ] as const) {
      const view = render(() => (
        <ToolCallPart part={lookup(name)} context={context(false)} />
      ));
      expect(view.container.textContent).toBe('');
      view.unmount();
    }
  });
});
