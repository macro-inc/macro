import { expect, test } from 'bun:test';
import { libraryStateReason, writesLibraryState } from '../library-state.ts';

const call = (tool: string, input: unknown) => ({
  tool,
  input,
  cwd: '/home/agent/workspace',
  environment: {},
});

test("the model can't write, edit or touch from a shell the state the package keeps", () => {
  for (const [tool, input] of [
    ['Write', { file_path: '/home/agent/workspace/state/jobs/j1.json' }],
    ['Edit', { file_path: '/w/state/private/sessions/wake/2026-12/x.jsonl' }],
    ['Bash', { command: 'rm -rf state/run/sessions/job' }],
    ['Bash', { command: 'echo {} >> state/log/blobs/abc.png' }],
  ] as const)
    expect(writesLibraryState(call(tool, input))).toBe(libraryStateReason);
});

test('it may read them, and write anything else', () => {
  for (const [tool, input] of [
    ['Read', { file_path: '/w/state/jobs/j1.json' }],
    ['Write', { file_path: '/w/state/memory/shared/notes.md' }],
    ['Bash', { command: 'git status' }],
  ] as const)
    expect(writesLibraryState(call(tool, input))).toBeUndefined();
});
