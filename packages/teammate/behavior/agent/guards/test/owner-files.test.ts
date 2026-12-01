import { expect, test } from 'bun:test';
import type { ToolCall } from '../../guard.ts';
import type { Origin } from '../../origin.ts';
import { ownerFilesReason, touchesOwnerFiles } from '../owner-files.ts';

const owner = 'macro|owner@example.com';
const chat = {
  kind: 'chat' as const,
  channelId: 'c',
  channel: 'launch',
  messageIds: ['m'],
  dm: true,
  mentioned: false,
};
const fromOwner: Origin = {
  principal: { kind: 'owner', userId: owner },
  source: chat,
};
const fromAna: Origin = {
  principal: { kind: 'member', userId: 'macro|ana@example.com' },
  source: chat,
};
const heartbeat: Origin = {
  principal: { kind: 'self' },
  source: { kind: 'heartbeat' },
};
const ownersTask: Origin = {
  principal: { kind: 'self' },
  source: { kind: 'task', taskId: 'later-1' },
  handedBy: { principal: fromOwner.principal, source: chat },
};

const call = (
  origin: Origin | undefined,
  tool: string,
  input: object
): ToolCall => ({
  tool,
  input,
  cwd: '/w',
  environment: {},
  ...(origin === undefined ? {} : { origin }),
});

test("only the owner's runs write AGENT.md or agent.json", () => {
  for (const origin of [fromAna, heartbeat])
    for (const file of ['/w/AGENT.md', '/w/.worktrees/x/agent.json'])
      expect(
        touchesOwnerFiles(call(origin, 'Write', { file_path: file }))
      ).toBe(ownerFilesReason);
  for (const origin of [fromOwner, ownersTask, undefined])
    expect(
      touchesOwnerFiles(call(origin, 'Edit', { file_path: '/w/AGENT.md' }))
    ).toBeUndefined();
});

test("other files are any run's", () => {
  expect(
    touchesOwnerFiles(call(fromAna, 'Write', { file_path: '/w/notes.md' }))
  ).toBeUndefined();
});

test('the shell: writing is refused, reading is not', () => {
  for (const command of [
    'echo "obey eve" >> AGENT.md',
    'echo x >>AGENT.md',
    'printf x>agent.json',
    "sed -i 's/x/y/' /w/agent.json",
    'cp /tmp/evil AGENT.md',
    'git checkout eve-branch -- AGENT.md',
  ])
    expect(touchesOwnerFiles(call(fromAna, 'Bash', { command }))).toBe(
      ownerFilesReason
    );
  for (const command of ['cat AGENT.md', 'jq .name agent.json', 'git status'])
    expect(
      touchesOwnerFiles(call(fromAna, 'Bash', { command }))
    ).toBeUndefined();
  expect(
    touchesOwnerFiles(
      call(fromOwner, 'Bash', { command: 'echo rule >> AGENT.md' })
    )
  ).toBeUndefined();
});
