/**
 * A reply run only talks. While it runs, the next message in its
 * conversation waits, so a reply run that drives the browser, solves a
 * CAPTCHA or works the desktop leaves the person who wrote next with no
 * answer for minutes. Those tools are refused in a reply run, with the way
 * out in the reason: hand the work to a run of its own with doLater. The
 * check reads the tool call, not a sandbox: it catches the agent reaching
 * for slow work by habit, which is what left people unanswered.
 */
import { capabilityServer } from '../claude.ts';
import { bashCommand, type Guard, type ToolCall } from '../guard.ts';
import { basename } from './path.ts';
import { commands, program } from './shell.ts';

/** The event a reply run is woken for (`events/sources/chat.ts`). */
export const replyEvent = 'conversations';

export const replyRunReason =
  'This run only talks, so the next message in the conversation is never kept waiting. Hand this to yourself with doLater (it posts your "on it" line once the task is saved), then end the run.';

/** The longest a reply run's shell command may ask to run. */
const longestCommandMs = 60_000;

const ownTool = `mcp__${capabilityServer}__`;
const scriptTool = `${ownTool}RunCapabilityScript`;
/** Tools that start work of their own: a subagent, or a shell left running. */
const detaching = new Set(['Task', 'Agent', 'Monitor']);

/** What a reply run may not touch: the capability areas that drive the computer, and their functions. */
export type Slow = {
  /** Area directories under `behavior/capabilities/`, e.g. `browser`. */
  readonly areas: readonly string[];
  /** Their functions, as `bin/agent <function>` names them. */
  readonly functions: readonly string[];
};

const field = (input: unknown, name: string): unknown =>
  typeof input === 'object' && input !== null && name in input
    ? Object.getOwnPropertyDescriptor(input, name)?.value
    : undefined;

/**
 * A script's source without its comments, and with its quoted strings kept
 * or emptied (`''`), so a capability named in a comment or a message is not
 * mistaken for a use of it. Template literals are kept: their `${}` is code.
 */
const codeOf = (source: string, strings: 'keep' | 'empty'): string => {
  let out = '';
  let index = 0;
  while (index < source.length) {
    const character = source.charAt(index);
    if (source.startsWith('//', index)) {
      const end = source.indexOf('\n', index);
      index = end === -1 ? source.length : end;
    } else if (source.startsWith('/*', index)) {
      const end = source.indexOf('*/', index + 2);
      index = end === -1 ? source.length : end + 2;
    } else if (character === "'" || character === '"') {
      let end = index + 1;
      while (end < source.length && source.charAt(end) !== character)
        end += source.charAt(end) === '\\' ? 2 : 1;
      out +=
        strings === 'keep'
          ? source.slice(index, end + 1)
          : `${character}${character}`;
      index = end + 1;
    } else {
      out += character;
      index += 1;
    }
  }
  return out;
};

/** Does a script reach a slow area: by importing its module, or through its part of the context? */
const scriptReaches = (source: string, { areas }: Slow): boolean => {
  const withStrings = codeOf(source, 'keep');
  const code = codeOf(source, 'empty');
  return areas.some((area) => {
    // Module paths are strings, so imports are read with them.
    const imported = new RegExp(
      `(from|import)\\s*\\(?\\s*['"][^'"]*capabilities/${area}/`
    );
    const used = new RegExp(
      `\\.\\s*${area}\\b|\\{[^}]*\\b${area}\\b[^}]*\\}\\s*=`
    );
    // `context['browser']`: a string, but used as code.
    const indexed = new RegExp(`\\[\\s*(['"\`])${area}\\1\\s*\\]`);
    return (
      imported.test(withStrings) || indexed.test(withStrings) || used.test(code)
    );
  });
};

/** What `bin/agent` (or `bun cli.ts`) is asked to do: the word after it. */
const verbOf = (argv: readonly string[], name: string): string | undefined => {
  if (name === 'agent') return argv[1];
  if (name !== 'bun') return undefined;
  const cli = argv.findIndex((word) => basename(word) === 'cli.ts');
  return cli === -1 ? undefined : argv[cli + 1];
};

/** Does a shell command call `bin/agent` with a slow function, or run a script with it? */
const commandReaches = (command: string, { functions }: Slow): boolean =>
  commands(command).some((each) => {
    const verb = verbOf(each.argv, program(each));
    return verb === 'exec' || (verb !== undefined && functions.includes(verb));
  });

/** Why a reply run may not make this call, or undefined. Any other run may. */
export const replyRun =
  (slow: Slow) =>
  (call: ToolCall): string | undefined => {
    if (call.event?.name !== replyEvent) return undefined;
    const { tool, input } = call;
    if (detaching.has(tool)) return replyRunReason;
    if (tool === scriptTool) {
      const source = field(input, 'source');
      return typeof source === 'string' && scriptReaches(source, slow)
        ? replyRunReason
        : undefined;
    }
    // Any other MCP server is the computer's (the desktop) or another slow one.
    if (tool.startsWith('mcp__') && !tool.startsWith(ownTool))
      return replyRunReason;
    const command = bashCommand(call);
    if (command === undefined) return undefined;
    const timeout = field(input, 'timeout');
    if (
      field(input, 'run_in_background') === true ||
      commands(command).some(({ background }) => background === true) ||
      (typeof timeout === 'number' && timeout > longestCommandMs) ||
      commandReaches(command, slow)
    )
      return replyRunReason;
    return undefined;
  };

export const replyRunGuard = (slow: Slow): Guard => ({
  name: 'reply-run',
  check: replyRun(slow),
});
