/**
 * The agent starts no other agent: a coding agent's CLI from a shell, or an
 * agent SDK from a script. Such a child runs outside the agent's guards, and
 * its work outside its wakes, jobs and budget. Work that should run beside
 * the current wake, or for a long time, is handed over with doLater. It
 * matches what people type, so it stops the reflex, not a call written to
 * hide (see `shell.ts`).
 */
import { bashCommand, type Guard, type ToolCall } from '../guard.ts';
import { commands, program } from './shell.ts';

export const noAgentsReason =
  "You don't start other agents: they would run outside your rules. Hand work that should run alongside, or for long, to yourself with doLater.";

/** Coding-agent CLIs, by the program name a shell runs. */
const agentPrograms: ReadonlySet<string> = new Set([
  'claude',
  'pi',
  'opencode',
  'codex',
  'aider',
  'gemini',
  'cursor-agent',
]);

/** A script that spawns one of them, or drives an agent SDK. */
const scriptSpawns: readonly RegExp[] = [
  /\b(Bun\.spawn(Sync)?|spawn(Sync)?|exec(File)?(Sync)?|Bun\.\$)\s*\(\s*\[?\s*['"`](claude|pi|opencode|codex|aider|gemini|cursor-agent)\b/,
  /\$`\s*(claude|pi|opencode|codex|aider|gemini|cursor-agent)\b/,
  /['"]@anthropic-ai\/claude-agent-sdk['"]/,
  /['"]@mariozechner\/pi-coding-agent['"]/,
  /['"]@opencode-ai\/sdk['"]/,
];

/** Why this call is refused, or undefined if it starts no agent. */
export const startsAgent = (call: ToolCall): string | undefined => {
  const command = bashCommand(call);
  if (command !== undefined)
    return commands(command).some((each) => agentPrograms.has(program(each)))
      ? noAgentsReason
      : undefined;
  if (!call.tool.endsWith('RunCapabilityScript')) return undefined;
  const source: unknown = Reflect.get(Object(call.input), 'source');
  const text =
    typeof source === 'string' ? source : JSON.stringify(call.input ?? {});
  return scriptSpawns.some((spawn) => spawn.test(text))
    ? noAgentsReason
    : undefined;
};

export const noAgents: Guard = { name: 'no-agents', check: startsAgent };
