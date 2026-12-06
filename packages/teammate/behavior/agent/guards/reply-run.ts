/**
 * A reply run only talks. While it runs, the next message in its
 * conversation waits, so a reply run that drives the browser, solves a
 * CAPTCHA or works the desktop leaves the person who wrote next with no
 * answer for minutes. Those tools are refused in a reply run, with the way
 * out in the reason: hand the work to a run of its own with doLater. The
 * check reads the tool call, not a sandbox: it catches the agent reaching
 * for slow work by habit, which is what left people unanswered.
 */
import type TypeScript from 'typescript';
import {
  bashCommand,
  type Guard,
  scriptTool,
  type ToolCall,
} from '../guard.ts';
import { basename } from './path.ts';
import { commands, program } from './shell.ts';

/** The event a reply run is woken for (`events/sources/chat.ts`). */
export const replyEvent = 'conversations';

export const replyRunReason =
  'This run only talks, so the next message in the conversation is never kept waiting. Hand this to yourself with doLater (it posts your "on it" line once the task is saved), then end the run.';

/** The longest a reply run's shell command may ask to run, in seconds (bash's `timeout`). */
const longestCommandSeconds = 60;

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
 * TypeScript, loaded the first time a reply run's script is read. Loading it
 * takes about 175 ms, which the agent's start and every capability script's
 * process (both load this module) would otherwise pay. `require` keeps the
 * guard synchronous, as every guard is.
 */
let loaded: typeof TypeScript | undefined;
const typescript = (): typeof TypeScript => {
  loaded ??= require('typescript') as typeof TypeScript;
  return loaded;
};

/** A module path into a slow area's directory. */
const intoArea = (
  ts: typeof TypeScript,
  specifier: TypeScript.Node | undefined,
  areas: readonly string[]
) =>
  specifier !== undefined &&
  ts.isStringLiteralLike(specifier) &&
  areas.some((area) => specifier.text.includes(`capabilities/${area}/`));

/** A property name, as written: `browser` in `.browser`, `['browser']` or `{ browser }`. */
const nameOf = (
  ts: typeof TypeScript,
  node: TypeScript.Node | undefined
): string | undefined =>
  node !== undefined && (ts.isIdentifier(node) || ts.isStringLiteralLike(node))
    ? node.text
    : undefined;

/**
 * Does a script reach a slow area: by importing its module, or through its
 * part of the context? Read from the script's syntax, so a name in a
 * comment or a message is not a use of it.
 */
const scriptReaches = (source: string, { areas }: Slow): boolean => {
  const ts = typescript();
  const file = ts.createSourceFile(
    'script.ts',
    source,
    ts.ScriptTarget.Latest,
    false,
    ts.ScriptKind.TS
  );
  const slow = (name: string | undefined) =>
    name !== undefined && areas.includes(name);
  const reaches = (node: TypeScript.Node): boolean => {
    if (
      (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) &&
      intoArea(ts, node.moduleSpecifier, areas)
    )
      return true;
    if (
      ts.isCallExpression(node) &&
      (node.expression.kind === ts.SyntaxKind.ImportKeyword ||
        nameOf(ts, node.expression) === 'require') &&
      intoArea(ts, node.arguments[0], areas)
    )
      return true;
    if (ts.isPropertyAccessExpression(node) && slow(node.name.text))
      return true;
    if (
      ts.isElementAccessExpression(node) &&
      slow(nameOf(ts, node.argumentExpression))
    )
      return true;
    if (
      ts.isBindingElement(node) &&
      slow(nameOf(ts, node.propertyName ?? node.name))
    )
      return true;
    return ts.forEachChild(node, reaches) ?? false;
  };
  return reaches(file);
};

/** What `bin/agent` (or `bun cli.ts`) is asked to do: the word after it. */
export const verbOf = (
  argv: readonly string[],
  name: string
): string | undefined => {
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
    if (tool === scriptTool) {
      const source = field(input, 'source');
      return typeof source === 'string' && scriptReaches(source, slow)
        ? replyRunReason
        : undefined;
    }
    // An MCP tool is the computer's (the desktop) or another slow one.
    if (tool.startsWith('mcp__')) return replyRunReason;
    const command = bashCommand(call);
    if (command === undefined) return undefined;
    const timeout = field(input, 'timeout');
    if (
      commands(command).some(({ background }) => background === true) ||
      (typeof timeout === 'number' && timeout > longestCommandSeconds) ||
      commandReaches(command, slow)
    )
      return replyRunReason;
    return undefined;
  };

export const replyRunGuard = (slow: Slow): Guard => ({
  name: 'reply-run',
  check: replyRun(slow),
});
