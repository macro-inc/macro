import { z } from 'zod';
import {
  type Catalog,
  describe,
  type Signatures,
  summarize,
} from './capability.ts';
import { describeError } from './error.ts';

/** Records a line for the agent to read with the script's result. */
export type Log = (...values: readonly unknown[]) => void;

/**
 * What a script's `main` is given. A script is an ordinary module: it
 * imports the functions it uses and passes them the context.
 *
 *     export const main = async ({ context, log }: Script<Context>) => ...
 */
export type Script<Context> = {
  readonly context: Context;
  readonly log: Log;
};

/** Where something is exported from: a file, and the name it has there. */
export type Exported = { readonly file: string; readonly name: string };

/**
 * A script that calls one exported function with the context and `input`,
 * which is written into it as JSON, or with the context alone if there is no
 * input. It is how a function is called from outside a script, e.g. from a
 * command line: the input is type-checked like any other script's.
 */
export const calling = (
  script: Exported,
  called: Exported,
  input?: unknown
): string =>
  [
    `import type { ${script.name} as Script } from ${JSON.stringify(script.file)};`,
    `import { ${called.name} as called } from ${JSON.stringify(called.file)};`,
    '',
    `export const main = ({ context }: Script) => called(context${input === undefined ? '' : `, ${JSON.stringify(input)}`});`,
  ].join('\n');

/** What running an agent-written module produced. `logs` is everything it passed to `log`. */
export type Executed =
  | {
      readonly kind: 'succeeded';
      readonly output: unknown;
      readonly logs: string;
    }
  | {
      readonly kind: 'failed';
      readonly error: string;
      readonly logs: string;
      /**
       * Why, as a class a span can record (the error's text is for the
       * agent): it didn't type-check, had no `main`, couldn't be loaded
       * (or checked), or threw while it ran.
       */
      readonly reason?: 'type_errors' | 'no_main' | 'load_failed' | 'threw';
    };

/**
 * Runs an agent-written module exporting `async main({ context, log })`
 * with the agent's context, and returns what `main` returned.
 */
/** What a run knows about the wake it belongs to, if any. */
export type ExecuteOptions = {
  /** The wake's id, which the script's calls carry for attribution. */
  readonly wakeId?: string;
  /** The tool call that runs it, which its side effects are keyed by, so a run cut off and resumed doesn't repeat them. */
  readonly invocationId?: string;
};

export type Execute = (
  source: string,
  options?: ExecuteOptions
) => Promise<Executed>;

/** A script's module, or the type errors that kept it from being loaded. */
export type Loaded =
  | { readonly kind: 'loaded'; readonly module: unknown }
  | { readonly kind: 'rejected'; readonly errors: string };

/**
 * Type-checks a script's source and turns it into its module, e.g. by
 * writing it to a file and importing it. Every call must load the source
 * afresh. Nothing else checks what a script passes to the functions it
 * calls, so a `Load` that doesn't check lets anything through.
 */
export type Load = (source: string) => Promise<Loaded>;

/** How the agent uses its capabilities: by writing code. */
export type CodeMode = {
  /** One line per capability; the agent always has this. */
  readonly catalog: string;
  /** The agent's own `Script` type, which every script annotates `main` with. */
  readonly script: Exported;
  /** Full docs for the named capabilities. */
  readonly describe: (names: readonly string[]) => Promise<string>;
  readonly execute: Execute;
};

const noMain = 'the script must export `async function main({ context, log })`';

/** A script that didn't type-check, and so never ran. */
export const typeErrors = (errors: string, logs = ''): Executed => ({
  kind: 'failed',
  error: `the script doesn't type-check, so it wasn't run:\n${errors}`,
  logs,
  reason: 'type_errors',
});

/**
 * Runs scripts in this process, against the same context the handlers use.
 * A script that never returns is never stopped.
 */
export const execute =
  <Context>(context: Context, load: Load): Execute =>
  async (source) => {
    const lines: string[] = [];
    const log: Log = (...values) => {
      lines.push(
        values
          .map((value) =>
            typeof value === 'string' ? value : JSON.stringify(value)
          )
          .join(' ')
      );
    };
    const logs = () => lines.join('\n');

    let loaded: Loaded;
    try {
      loaded = await load(source);
    } catch (error) {
      return {
        kind: 'failed',
        error: describeError(error),
        logs: logs(),
        reason: 'load_failed',
      };
    }
    try {
      if (loaded.kind === 'rejected') return typeErrors(loaded.errors, logs());
      const { module } = loaded;
      if (
        typeof module !== 'object' ||
        module === null ||
        !('main' in module) ||
        typeof module.main !== 'function'
      )
        return {
          kind: 'failed',
          error: noMain,
          logs: logs(),
          reason: 'no_main',
        };
      const script: Script<Context> = { context, log };
      const output: unknown = await module.main(script);
      return { kind: 'succeeded', output, logs: logs() };
    } catch (error) {
      return {
        kind: 'failed',
        error: describeError(error),
        logs: logs(),
        reason: 'threw',
      };
    }
  };

/**
 * Marks the line a script's process prints its result on, so the rest of
 * what it printed can be told apart from it.
 */
const resultMarker = '\u0000muppet-result\u0000';

const ExecutedSchema = z.union([
  z.object({
    kind: z.literal('succeeded'),
    // A main that returns nothing prints no `output` key at all.
    output: z.unknown().optional(),
    logs: z.string(),
  }),
  z.object({
    kind: z.literal('failed'),
    error: z.string(),
    logs: z.string(),
    reason: z
      .enum(['type_errors', 'no_main', 'load_failed', 'threw'])
      .optional(),
  }),
]);

/** The line a script's process prints its result on, for `inSubprocess` to read. */
export const resultLine = (executed: Executed): string =>
  `${resultMarker}${JSON.stringify(executed)}\n`;

/** How a script's process ended. */
export type Exited =
  | {
      readonly kind: 'exited';
      readonly code: number;
      readonly stdout: string;
      readonly stderr: string;
    }
  | {
      readonly kind: 'timedOut';
      readonly stdout: string;
      readonly stderr: string;
    };

const tail = (text: string): string => text.trim().slice(-500);

/**
 * Runs each script in a process of its own, so a script holds nothing the
 * agent's process does but what it is given: e.g. no credential. `run`
 * starts that process with the source on its stdin (an agent's `exec`
 * command), and stops it at `timeoutMs`; the process prints its result with
 * `resultLine`. Whatever else it prints is added to the script's logs.
 */
export const inSubprocess =
  ({
    run,
    timeoutMs,
  }: {
    readonly run: (
      source: string,
      options: { readonly timeoutMs: number } & ExecuteOptions
    ) => Promise<Exited>;
    readonly timeoutMs: number;
  }): Execute =>
  async (source, options = {}) => {
    const exited = await run(source, { timeoutMs, ...options });
    const at = exited.stdout.lastIndexOf(resultMarker);
    const stray = (
      at === -1 ? exited.stdout : exited.stdout.slice(0, at)
    ).trim();
    if (exited.kind === 'timedOut')
      return {
        kind: 'failed',
        error: `the script was stopped after ${timeoutMs}ms`,
        logs: stray,
      };
    const parsed =
      at === -1
        ? undefined
        : ExecutedSchema.safeParse(
            (() => {
              try {
                return JSON.parse(
                  exited.stdout.slice(at + resultMarker.length)
                );
              } catch {
                return undefined;
              }
            })()
          );
    if (parsed === undefined || !parsed.success)
      return {
        kind: 'failed',
        error: `the script process exited ${exited.code} without a result: ${tail(exited.stderr)}`,
        logs: stray,
      };
    const logs = [parsed.data.logs, stray]
      .filter((text) => text !== '')
      .join('\n');
    return parsed.data.kind === 'succeeded'
      ? { kind: 'succeeded', output: parsed.data.output, logs }
      : { ...parsed.data, logs };
  };

export const codeMode = <Context>(
  catalog: Catalog,
  context: Context,
  {
    load,
    signatures,
    script,
    run,
  }: {
    readonly load: Load;
    readonly signatures: Signatures;
    readonly script: Exported;
    /** How scripts are run; in this process, with `context`, unless given. */
    readonly run?: Execute;
  }
): CodeMode => ({
  catalog: summarize(catalog),
  script,
  describe: (names) => describe(catalog, names, signatures),
  execute: run ?? execute(context, load),
});
