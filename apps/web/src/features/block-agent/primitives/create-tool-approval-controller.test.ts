/** @vitest-environment jsdom */

import type { PendingInteraction } from '@service-agent-fold/generated/types';
import type { SubagentRunSnapshot } from '@service-agent-harness/client';
import { err, ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  createToolApprovalController,
  type ToolApprovalSource,
} from './create-tool-approval-controller';

const held = {
  kind: 'tool_approval',
  approvalId: 'approval-1',
  turn: 0,
  serverSlug: 'macro',
  serverName: 'Macro',
  toolName: 'ListEmails',
  requestedBy: 'macro|julia@example.com',
} satisfies PendingInteraction;

const permission = {
  kind: 'permission',
  requestId: 7,
  turn: 0,
  toolCall: 'tool',
  options: [],
} satisfies PendingInteraction;

const heldItem = {
  approvalId: 'approval-1',
  serverSlug: 'macro',
  serverName: 'Macro',
  toolName: 'ListEmails',
  requestedBy: 'macro|julia@example.com',
  approver: undefined,
  sessionId: 'session-a',
};

const subagentHold = {
  approvalId: 'approval-3',
  serverSlug: 'macro-sdk',
  serverName: 'Macro',
  toolName: 'ExecuteCode',
  arguments: { methods: [], sdk: 'export async function main() {}' },
  requestedBy: 'macro|wolf@example.com',
  approver: 'wolf@example.com',
};

const runningRun: SubagentRunSnapshot = {
  runId: 'run-1',
  title: 'Audit Q3 numbers',
  mode: 'active',
  status: 'running',
  model: 'auto',
  startedAt: '2026-12-11T00:00:00Z',
  toolCount: 1,
  pendingApprovals: [subagentHold],
};

type Answer = ToolApprovalSource['answer'];

function setup(viewer: string, canEdit = true) {
  const [pending, setPending] = createSignal<PendingInteraction[]>([
    permission,
    held,
  ]);
  const [runs, setRuns] = createSignal<SubagentRunSnapshot[]>([]);
  const answer = vi.fn<Answer>(() =>
    Promise.resolve(ok({ status: 'approved' as const }))
  );
  const onFailure = vi.fn();
  const { controller, dispose } = createRoot((dispose) => ({
    controller: createToolApprovalController({
      sessionId: () => 'session-a',
      pending,
      subagentRuns: runs,
      ownerId: () => 'macro|wolf@example.com',
      userId: () => viewer,
      canEdit: () => canEdit,
      onFailure,
      answer,
    }),
    dispose,
  }));
  return { controller, dispose, answer, onFailure, setPending, setRuns };
}

describe('createToolApprovalController', () => {
  it('lists only held tool calls', () => {
    const { controller, dispose } = setup('macro|wolf@example.com');
    expect(controller.pending()).toEqual([heldItem]);
    dispose();
  });

  it('lets the owner approve and decline', async () => {
    const { controller, dispose, answer } = setup('macro|wolf@example.com');
    expect(controller.canApprove()).toBe(true);
    await expect(controller.answer('approval-1', 'approve')).resolves.toBe(
      true
    );
    expect(answer).toHaveBeenCalledWith('session-a', 'approval-1', 'approve');
    dispose();
  });

  it('lets an editor only cancel', async () => {
    const { controller, dispose, answer } = setup('macro|julia@example.com');
    expect(controller.canApprove()).toBe(false);
    expect(controller.canCancel()).toBe(true);
    await expect(controller.answer('approval-1', 'approve')).resolves.toBe(
      false
    );
    expect(answer).not.toHaveBeenCalled();
    await expect(controller.answer('approval-1', 'cancel')).resolves.toBe(true);
    expect(answer).toHaveBeenCalledWith('session-a', 'approval-1', 'cancel');
    dispose();
  });

  it('lets a viewer do nothing', async () => {
    const { controller, dispose, answer } = setup(
      'macro|visitor@example.com',
      false
    );
    await expect(controller.answer('approval-1', 'cancel')).resolves.toBe(
      false
    );
    expect(answer).not.toHaveBeenCalled();
    dispose();
  });

  it('does not answer a call that is no longer held', async () => {
    const { controller, dispose, answer, setPending } = setup(
      'macro|wolf@example.com'
    );
    setPending([]);
    await expect(controller.answer('approval-1', 'deny')).resolves.toBe(false);
    expect(answer).not.toHaveBeenCalled();
    dispose();
  });

  it('says so when somebody answered first', async () => {
    const { controller, dispose, answer, onFailure } = setup(
      'macro|wolf@example.com'
    );
    answer.mockResolvedValueOnce(
      err([{ code: 'CONFLICT' as const, message: 'already resolved' }])
    );
    await expect(controller.answer('approval-1', 'deny')).resolves.toBe(false);
    expect(onFailure).toHaveBeenCalledWith(
      'That tool call was already answered'
    );
    dispose();
  });

  it('lets only the approver a permission hold names answer it', async () => {
    const hold = {
      ...held,
      approvalId: 'approval-2',
      serverSlug: 'macro-sdk',
      toolName: 'ExecuteCode',
      // The owner's email; the fold's generated type doesn't carry it yet.
      approver: 'wolf@example.com',
    };
    const owner = setup('macro|wolf@example.com');
    owner.setPending([hold]);
    const [ownerItem] = owner.controller.pending();
    expect(owner.controller.canApprove(ownerItem)).toBe(true);
    await expect(
      owner.controller.answer('approval-2', 'approve_and_remember')
    ).resolves.toBe(true);
    owner.dispose();

    const editor = setup('macro|julia@example.com');
    editor.setPending([hold]);
    const [editorItem] = editor.controller.pending();
    expect(editor.controller.canApprove(editorItem)).toBe(false);
    await expect(editor.controller.answer('approval-2', 'deny')).resolves.toBe(
      false
    );
    expect(editor.answer).not.toHaveBeenCalled();
    editor.dispose();
  });

  it("answers a subagent's held call on the run's own session", async () => {
    const { controller, dispose, answer, setRuns } = setup(
      'macro|wolf@example.com'
    );
    setRuns([runningRun]);
    expect(controller.pending()).toEqual([
      heldItem,
      {
        ...subagentHold,
        sessionId: 'run-1',
        subagent: { runId: 'run-1', title: 'Audit Q3 numbers' },
      },
    ]);

    await expect(
      controller.answer('approval-3', 'approve_and_remember')
    ).resolves.toBe(true);
    expect(answer).toHaveBeenCalledWith(
      'run-1',
      'approval-3',
      'approve_and_remember'
    );

    await expect(controller.answer('approval-1', 'approve')).resolves.toBe(
      true
    );
    expect(answer).toHaveBeenLastCalledWith(
      'session-a',
      'approval-1',
      'approve'
    );
    dispose();
  });

  it("drops a subagent's held call once its run has settled", async () => {
    const { controller, dispose, answer, setRuns, setPending } = setup(
      'macro|wolf@example.com'
    );
    setPending([]);
    setRuns([runningRun]);
    expect(controller.pending()).toHaveLength(1);

    setRuns([{ ...runningRun, status: 'completed' }]);
    expect(controller.pending()).toEqual([]);
    await expect(controller.answer('approval-3', 'approve')).resolves.toBe(
      false
    );
    expect(answer).not.toHaveBeenCalled();
    dispose();
  });

  it('keeps one object per hold across polls, so its card stays mounted', () => {
    const { controller, dispose, setRuns } = setup('macro|wolf@example.com');
    setRuns([runningRun]);
    const first = controller.pending();
    setRuns([{ ...runningRun, toolCount: 2 }]);
    const second = controller.pending();
    expect(second[0]).toBe(first[0]);
    expect(second[1]).toBe(first[1]);
    dispose();
  });
});
