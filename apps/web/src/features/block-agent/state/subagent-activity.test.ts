import {
  cleanSubagentMarkdown,
  filterLiveSubagentSteps,
  formatSubagentModelBadge,
  type SubagentTransport,
  sanitizeLiveSubagentStep,
  useSessionSubagents,
} from '@core/agent-session/session-subagents';
import type {
  FoldedMessage,
  SessionNotification,
} from '@service-agent-fold/generated/types';
import type { SubagentRunSnapshot } from '@service-agent-harness/client';
import { ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createToolApprovalController } from '../primitives/create-tool-approval-controller';
import { detectSubagentActivity } from './subagent-activity';

function userMessage(turn: number, text: string): FoldedMessage {
  return {
    agentSessionId: 'sess-1',
    key: `${turn}:user`,
    turn,
    author: { kind: 'user', userId: 'macro|owner@example.com' },
    parts: [{ kind: 'text', text }],
    requestId: null,
    pending: false,
    stop: null,
    segments: [],
    phase: null,
    postedAt: null,
  };
}

function agentToolMessage(
  turn: number,
  toolName: string,
  options: {
    status?: 'pending' | 'running' | 'completed' | 'failed';
    detail?: FoldedMessage['parts'][number] extends infer P
      ? P extends { kind: 'tool_use'; detail: infer D }
        ? D
        : never
      : never;
    name?: FoldedMessage['parts'][number] extends infer P
      ? P extends { kind: 'tool_use'; name: infer N }
        ? N
        : never
      : never;
  } = {}
): FoldedMessage {
  return {
    agentSessionId: 'sess-1',
    key: `${turn}:agent`,
    turn,
    author: { kind: 'agent' },
    parts: [
      {
        kind: 'tool_use',
        id: `call-${turn}`,
        name: options.name ?? { kind: 'native', name: toolName },
        status: options.status ?? 'completed',
        detail: options.detail ?? {
          kind: 'macro',
          input: {},
          output: null,
          error: null,
        },
      },
    ],
    requestId: null,
    pending: false,
    stop: null,
    segments: [],
    phase: null,
    postedAt: null,
  };
}

function sampleRun(
  overrides: Partial<SubagentRunSnapshot> = {}
): SubagentRunSnapshot {
  return {
    runId: 'run-1',
    title: 'Audit Q3 numbers',
    mode: 'active',
    status: 'running',
    model: 'google/gemini-4-hydrogen',
    tier: 'hydrogen',
    reasoningEffort: 'low',
    startedAt: '2026-12-10T00:00:00Z',
    finishedAt: null,
    toolCount: 2,
    currentTool: 'ExecuteCode',
    recentSteps: ['Searching documents'],
    artifacts: [],
    resultPreview: null,
    ...overrides,
  };
}

describe('detectSubagentActivity', () => {
  it('stays inactive on Flag-OFF sessions with ordinary tools and text', () => {
    const messages = [
      userMessage(1, 'Summarize my inbox'),
      agentToolMessage(1, 'ExecuteCode'),
      agentToolMessage(2, 'WebSearch'),
    ];
    expect(detectSubagentActivity(messages, [])).toEqual({
      hasActivity: false,
      triggerCount: 0,
      hasActiveTool: false,
    });
  });

  it('ignores plain text mentioning <m-notifications> and subagent.finished', () => {
    const quoted =
      '<m-notifications><event kind="subagent.finished">{"title":"Audit"}</event></m-notifications>';
    const messages = [
      userMessage(1, quoted),
      {
        ...userMessage(2, quoted),
        key: '2:agent',
        author: { kind: 'agent' as const },
      },
    ];
    expect(detectSubagentActivity(messages, [])).toEqual({
      hasActivity: false,
      triggerCount: 0,
      hasActiveTool: false,
    });
  });

  it('ignores non-Macro external MCP tools named Delegate, StopRun, or MessageRun', () => {
    const otherDetail = {
      kind: 'other' as const,
      acpKind: 'other',
      input: null,
      output: null,
      result: null,
      error: null,
    };
    const messages = [
      agentToolMessage(1, 'Delegate', {
        name: { kind: 'mcp', server: 'linear', tool: 'Delegate' },
        detail: otherDetail,
        status: 'running',
      }),
      agentToolMessage(2, 'StopRun', {
        detail: otherDetail,
      }),
      agentToolMessage(3, 'MessageRun', {
        detail: otherDetail,
      }),
    ];
    expect(detectSubagentActivity(messages, [])).toEqual({
      hasActivity: false,
      triggerCount: 0,
      hasActiveTool: false,
    });
  });

  it('activates on Macro Delegate, StopRun, or MessageRun calls and tracks active tool status', () => {
    const settled = [
      userMessage(1, 'Audit workspace'),
      agentToolMessage(1, 'Delegate', { status: 'completed' }),
      agentToolMessage(2, 'MessageRun', { status: 'completed' }),
    ];
    expect(detectSubagentActivity(settled, [])).toEqual({
      hasActivity: true,
      triggerCount: 2,
      hasActiveTool: false,
    });

    const active = [
      userMessage(1, 'Audit workspace'),
      agentToolMessage(1, 'Delegate', { status: 'running' }),
    ];
    expect(detectSubagentActivity(active, [])).toEqual({
      hasActivity: true,
      triggerCount: 1,
      hasActiveTool: true,
    });
  });

  it('activates when a subagent.finished notification is present', () => {
    const notification: SessionNotification = {
      id: 'notif-1',
      createdAt: '2026-12-10T00:00:00Z',
      turn: 2,
      subjectId: 'run-1',
      actionId: 'action-1',
      systemTurn: true,
      kind: 'subagent.finished',
      payload: {
        title: 'Audit Q3 numbers',
        status: 'completed',
        summary: 'Done',
        model: 'auto',
      },
    };
    expect(detectSubagentActivity([], [notification])).toEqual({
      hasActivity: true,
      triggerCount: 1,
      hasActiveTool: false,
    });
  });
});

describe('useSessionSubagents', () => {
  it('makes zero /subagents fetches when disabled (Flag-OFF sessions) and fetches once enabled', async () => {
    const calls: string[] = [];
    let runsToReturn: SubagentRunSnapshot[] = [
      sampleRun({ status: 'running' }),
    ];
    const transport: SubagentTransport = {
      listSubagentRuns: async (sessionId) => {
        calls.push(sessionId);
        return { isErr: () => false, value: { runs: runsToReturn } };
      },
      stopSubagentRun: async () => ({ isOk: () => true }),
    };

    let dispose: (() => void) | undefined;
    try {
      const [messages, setMessages] = createSignal<FoldedMessage[]>([
        userMessage(1, 'Hello'),
        agentToolMessage(1, 'ExecuteCode'),
      ]);
      const [trigger, setTrigger] = createSignal(0);

      let api!: ReturnType<typeof useSessionSubagents>;
      createRoot((d) => {
        dispose = d;
        const activity = () => detectSubagentActivity(messages());
        api = useSessionSubagents({
          sessionId: () => 'flag-off-test-session',
          enabled: () => activity().hasActivity,
          triggerKey: () => `${activity().triggerCount}:${trigger()}`,
          transport,
        });
      });

      await Promise.resolve();
      expect(calls).toEqual([]);
      expect(api.runs()).toEqual([]);
      expect(api.runningRuns()).toEqual([]);

      // Flag-ON turn emits a Delegate call -> fetches live running snapshot.
      setMessages([
        userMessage(1, 'Audit workspace'),
        agentToolMessage(1, 'Delegate'),
      ]);
      await Promise.resolve();
      await Promise.resolve();
      expect(calls).toEqual(['flag-off-test-session']);
      expect(api.runningRuns()).toHaveLength(1);

      // Once run settles, runningRuns drops to 0 (SubagentDock vanishes).
      runsToReturn = [
        sampleRun({
          status: 'completed',
          finishedAt: '2026-12-10T00:00:05Z',
        }),
      ];
      setTrigger((n) => n + 1);
      await Promise.resolve();
      await Promise.resolve();
      expect(api.runs()).toHaveLength(1);
      expect(api.runningRuns()).toHaveLength(0);
    } finally {
      dispose?.();
    }
  });
});

describe('subagent held calls', () => {
  it("lists a polled run's held calls with the parent's own, until the run settles", async () => {
    const held: SubagentRunSnapshot = sampleRun({
      runId: 'run-held',
      pendingApprovals: [
        {
          approvalId: 'approval-child',
          serverSlug: 'macro-sdk',
          serverName: 'Macro',
          toolName: 'ExecuteCode',
          arguments: { methods: [], sdk: 'export async function main() {}' },
          requestedBy: 'macro|owner@example.com',
          approver: 'owner@example.com',
        },
      ],
    });
    let runsToReturn: SubagentRunSnapshot[] = [held];
    const transport: SubagentTransport = {
      listSubagentRuns: async () => ({
        isErr: () => false,
        value: { runs: runsToReturn },
      }),
      stopSubagentRun: async () => ({ isOk: () => true }),
    };

    let dispose: (() => void) | undefined;
    try {
      const [trigger, setTrigger] = createSignal(0);
      let controller!: ReturnType<typeof createToolApprovalController>;
      createRoot((d) => {
        dispose = d;
        const subagents = useSessionSubagents({
          sessionId: () => 'parent-with-held-run',
          enabled: () => true,
          triggerKey: trigger,
          transport,
        });
        controller = createToolApprovalController({
          sessionId: () => 'parent-with-held-run',
          pending: () => [],
          subagentRuns: subagents.runs,
          ownerId: () => 'macro|owner@example.com',
          userId: () => 'macro|owner@example.com',
          canEdit: () => true,
          onFailure: () => {},
          answer: async () => ok({ status: 'approved' as const }),
        });
      });

      await Promise.resolve();
      await Promise.resolve();
      expect(
        controller.pending().map((request) => ({
          approvalId: request.approvalId,
          sessionId: request.sessionId,
          subagent: request.subagent,
        }))
      ).toEqual([
        {
          approvalId: 'approval-child',
          sessionId: 'run-held',
          subagent: { runId: 'run-held', title: 'Audit Q3 numbers' },
        },
      ]);

      // The answer resumed the run; the next poll lists no held call.
      runsToReturn = [{ ...held, pendingApprovals: undefined }];
      setTrigger(1);
      await Promise.resolve();
      await Promise.resolve();
      expect(controller.pending()).toEqual([]);
    } finally {
      dispose?.();
    }
  });
});

describe('subagent display helpers', () => {
  it('formats crisp tier/model badges without raw provider slugs', () => {
    expect(formatSubagentModelBadge('auto', 'low', 'flash')).toBe('Flash');
    expect(formatSubagentModelBadge('auto', 'low', 'hydrogen')).toBe(
      'Hydrogen'
    );
    expect(formatSubagentModelBadge('auto', 'medium', 'neon_medium')).toBe(
      'Neon Med'
    );
    expect(formatSubagentModelBadge('auto', 'high', 'neon_high')).toBe(
      'Neon High'
    );
  });

  it('strips stray raw UUID noise while preserving Macro mention XML tags', () => {
    const tag =
      '<m-document-mention>{"documentId":"6a7265a3-1234-5678-9abc-def012345678","documentName":"Q3 Plan","blockName":"md","blockParams":{}}</m-document-mention>';
    const cleaned = cleanSubagentMarkdown(
      `Updated ${tag} (id 6a7265a3-1234-5678-9abc-def012345678) and removed \`6a7265a3-1234-5678-9abc-def012345678\`.`
    );
    expect(cleaned).toContain(tag);
    expect(cleaned).not.toContain('(id 6a7265a3');
    expect(cleaned).not.toContain('`6a7265a3');
  });

  it('hides transient step failure strings while a subagent is still running', () => {
    expect(sanitizeLiveSubagentStep('A step failed')).toBeUndefined();
    expect(
      sanitizeLiveSubagentStep('A step failed · typecheck')
    ).toBeUndefined();
    expect(sanitizeLiveSubagentStep('Step interrupted')).toBeUndefined();
    expect(sanitizeLiveSubagentStep('Searching documents · Q3')).toBe(
      'Searching documents · Q3'
    );
    expect(
      filterLiveSubagentSteps([
        'A step failed',
        'Searching documents · Q3',
        'Step interrupted',
      ])
    ).toEqual(['Searching documents · Q3']);
  });
});
