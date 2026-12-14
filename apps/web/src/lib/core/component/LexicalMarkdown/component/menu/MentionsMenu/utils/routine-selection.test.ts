import { createEditor } from 'lexical';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const { publishRoutineTemplate } = vi.hoisted(() => ({
  publishRoutineTemplate: vi.fn(),
}));
vi.mock('@app/features/routines/queries/templates', () => ({
  publishRoutineTemplate,
}));
// The block table loads every block module; routines here never need it.
vi.mock('@core/constant/allBlocks', () => ({ fileTypeToBlockName: vi.fn() }));
vi.mock('../../../../plugins', () => ({
  REMOVE_INLINE_SEARCH_COMMAND: 'remove-search',
}));
vi.mock('../../../../plugins/await', () => ({
  INSERT_AWAIT_NODE_COMMAND: 'insert-pending',
  REPLACE_AWAIT_NODE_COMMAND: 'replace-pending',
}));
vi.mock('../../../../plugins/mentions', () => ({
  INSERT_AGENT_SESSION_MENTION_COMMAND: 'insert-session',
  INSERT_DOCUMENT_MENTION_COMMAND: 'insert-document',
  INSERT_DATE_MENTION_COMMAND: 'insert-date',
  INSERT_GROUP_MENTION_COMMAND: 'insert-group',
}));
vi.mock('../../../../utils/mentionsUtils', () => ({
  handleUserMention: vi.fn(),
}));

import type { RoutineMentionItem } from '../../../../utils/mentionsUtils';
import { createItemHandler } from './mentionHandlers';

const item: RoutineMentionItem = {
  kind: 'routine',
  id: 'routine-1',
  data: { id: 'routine-1', name: 'Weekly digest' },
};

/** A publish whose outcome the test decides. */
function heldPublish() {
  let settle!: (shared: boolean) => void;
  publishRoutineTemplate.mockImplementationOnce(
    () =>
      new Promise<void>((resolve, reject) => {
        settle = (shared) =>
          shared ? resolve() : reject(new Error('Refused'));
      })
  );
  return (shared: boolean) => settle(shared);
}

/** An editor whose commands are recorded; only the pending chip is handled. */
function editorHandlingPending() {
  const editor = createEditor();
  const dispatchCommand = vi
    .spyOn(editor, 'dispatchCommand')
    .mockImplementation((command) => String(command) === 'insert-pending');
  return {
    dispatchCommand,
    handler: createItemHandler({ editor, blockId: 'doc-1', blockName: 'md' }),
  };
}

/** The pending chip's id, from the command that inserted it. */
function pendingAwaitId(calls: unknown[][]) {
  const payload = calls.find(([command]) => command === 'insert-pending')?.[1];
  if (!payload || typeof payload !== 'object' || !('awaitId' in payload))
    throw new Error('No pending chip was inserted');
  return payload.awaitId;
}

describe('routine menu selection', () => {
  beforeEach(() => {
    publishRoutineTemplate.mockReset();
  });

  it('shows a pending chip at once and swaps it for the routine once shared', async () => {
    const settle = heldPublish();
    const { dispatchCommand, handler } = editorHandlingPending();
    const selecting = handler(item);
    expect(dispatchCommand).toHaveBeenNthCalledWith(2, 'insert-pending', {
      awaitId: expect.any(String),
      text: 'Sharing Weekly digest',
    });
    const awaitId = pendingAwaitId(dispatchCommand.mock.calls);

    await vi.waitFor(() => expect(publishRoutineTemplate).toHaveBeenCalled());
    expect(dispatchCommand).not.toHaveBeenCalledWith(
      'replace-pending',
      expect.anything()
    );
    settle(true);
    await selecting;
    expect(dispatchCommand).toHaveBeenLastCalledWith('replace-pending', {
      awaitId,
      $createReplacement: expect.any(Function),
    });
  });

  it('removes the pending chip when sharing fails', async () => {
    const settle = heldPublish();
    const { dispatchCommand, handler } = editorHandlingPending();
    const selecting = handler(item);
    await vi.waitFor(() => expect(publishRoutineTemplate).toHaveBeenCalled());
    settle(false);
    await selecting;
    expect(dispatchCommand).toHaveBeenLastCalledWith('replace-pending', {
      awaitId: expect.any(String),
    });
  });
});
