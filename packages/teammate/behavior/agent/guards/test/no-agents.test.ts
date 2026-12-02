import { expect, test } from 'bun:test';
import { noAgentsReason, startsAgent } from '../no-agents.ts';

const call = (tool: string, input: unknown) =>
  startsAgent({ tool, input, cwd: '/agent', environment: {} });
const bash = (command: string) => call('Bash', { command });
const run = (source: string) =>
  call('mcp__agent__RunCapabilityScript', { source });

test('a coding agent started from a shell or a script is refused', () => {
  for (const refused of [
    bash('claude -p "summarize the repo" --dangerously-skip-permissions'),
    bash('env FOO=1 claude -p hi'),
    bash('/usr/local/bin/claude -p hi'),
    bash('nohup pi "fix the tests" &'),
    bash('bash -c "opencode run fix"'),
    bash('cd /tmp && codex exec "write it"'),
    run(
      'export async function main() { return Bun.spawn(["claude", "-p", "hi"]).exited; }'
    ),
    run(
      'import { query } from "@anthropic-ai/claude-agent-sdk";\nexport async function main() { return query; }'
    ),
    run(
      'import { createAgentSession } from "@mariozechner/pi-coding-agent";\nexport async function main() { return createAgentSession; }'
    ),
  ])
    expect(refused).toBe(noAgentsReason);
});

test('naming an agent is not starting one', () => {
  for (const allowed of [
    bash('echo "ask claude later"'),
    bash('git commit -m "fix(pi): round"'),
    bash('ls pictures'),
    run('export async function main() { return "claude"; }'),
    call('Read', { file_path: '/agent/notes/claude.md' }),
  ])
    expect(allowed).toBeUndefined();
});
