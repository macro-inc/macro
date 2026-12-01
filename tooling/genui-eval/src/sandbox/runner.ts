/**
 * Runs one ExecuteCode program against the eval's stubs, in its own process:
 * `bun runner.ts <job.json>`. `macro` answers the case's reads and nothing
 * else; `execution.views.present` checks the view with the real decoder and
 * throws the production error text when it does not decode. Prints one JSON
 * line: the outcome, the presented views and the reads made.
 */
import { MacroApiError, installed } from './stub-sdk';

interface Job {
  programPath: string;
  reads: { call: string; label: string; value: unknown }[];
  decoder: string;
  offer: string;
  executionId: string;
}

/** `MAX_VIEW_BYTES` in agent_code_mode's views.rs. */
const MAX_VIEW_BYTES = 32 * 1024;

const job: Job = JSON.parse(await Bun.file(process.argv[2]).text());
const presented: { raw: unknown; decoded: unknown | null; error: string | null }[] = [];
const activity: { id: number; label: string; status: string }[] = [];
const unmatched: string[] = [];

// Programs log freely; keep stdout for the outcome line.
console.log = (...args: unknown[]) => console.error(...args);
console.info = console.log;

function decode(view: unknown): { ok?: unknown; error?: string } {
  const result = Bun.spawnSync([job.decoder, 'decode', job.offer], {
    stdin: Buffer.from(`${JSON.stringify(view)}\n`),
  });
  return JSON.parse(result.stdout.toString().trim());
}

function present(view: unknown): Promise<void> {
  const size = Buffer.byteLength(JSON.stringify(view ?? null));
  if (size > MAX_VIEW_BYTES) {
    const message = `The view was not presented: it is ${size} bytes, over the ${MAX_VIEW_BYTES}-byte limit. Present fewer widgets, or chart fewer labels with values rounded to fewer digits.`;
    presented.push({ raw: view, decoded: null, error: message });
    return Promise.reject(new MacroApiError(400, message));
  }
  const decoded = decode(view);
  if (decoded.error !== undefined) {
    const message = `The view was not presented: it does not match the PresentView schema. ${decoded.error}. Fix it and present the whole view again.`;
    presented.push({ raw: view, decoded: null, error: decoded.error });
    return Promise.reject(new MacroApiError(400, message));
  }
  presented.push({ raw: view, decoded: decoded.ok, error: null });
  return Promise.resolve();
}

/** The read a finished chain names: exactly, else by its path without handle ids. */
function lookup(chain: string) {
  const exact = job.reads.find((read) => read.call === chain);
  if (exact) return exact;
  const bare = (call: string) => call.replace(/\("(?:[^"\\]|\\.)*"\)/g, '');
  const loose = job.reads.filter((read) => bare(read.call) === bare(chain));
  return loose.length === 1 ? loose[0] : undefined;
}

let nextActivity = 1;

/** A chain from `macro`: property reads extend it, calls record a handle's id, awaiting it reads. */
function node(chain: string): unknown {
  const settle = () => {
    const read = lookup(chain);
    const id = nextActivity++;
    if (!read) {
      unmatched.push(chain);
      activity.push({ id, label: chain, status: 'failed' });
      return Promise.reject(
        new MacroApiError(
          404,
          `macro.${chain} returned nothing in this eval workspace. The workspace data this turn can read: ${job.reads.map((r) => `macro.${r.call}(...)`).join(', ')}.`,
        ),
      );
    }
    activity.push({ id, label: read.label, status: 'succeeded' });
    return Promise.resolve(structuredClone(read.value));
  };
  const target = () => {};
  return new Proxy(target, {
    get(_target, property) {
      if (property === 'then') {
        const promise = settle();
        return promise.then.bind(promise);
      }
      if (property === Symbol.asyncIterator) {
        return async function* () {
          const value = await settle();
          if (Array.isArray(value)) yield* value;
          else yield value;
        };
      }
      if (typeof property === 'symbol') return undefined;
      return node(chain ? `${chain}.${property}` : property);
    },
    apply(_target, _this, args) {
      // A handle's id stays in the chain: byId("x").rows.
      const first = args[0];
      return node(typeof first === 'string' ? `${chain}(${JSON.stringify(first)})` : chain);
    },
  });
}

const macro = node('');
installed.macro = macro;
const execution = {
  id: job.executionId,
  views: { present },
  reviews: {
    create: () => Promise.reject(new MacroApiError(400, 'Reviews are not available in this eval.')),
  },
};

let outcome: { status: 'succeeded' | 'failed'; result: unknown; error: string | null };
try {
  const program = await import(job.programPath);
  if (typeof program.main !== 'function') throw new Error('Export an async main(context: CodeContext) function.');
  const value = await program.main({
    macro,
    token: 'eval-token',
    hosts: {},
    webAppUrl: 'https://macro.com',
    session: {},
    sessionId: 'eval-session',
    execution,
    executionId: job.executionId,
  });
  outcome = { status: 'succeeded', result: value ?? null, error: null };
} catch (error) {
  outcome = { status: 'failed', result: null, error: String(error) };
}
process.stdout.write(`${JSON.stringify({ ...outcome, presented, activity, unmatched })}\n`);
process.exit(0);
