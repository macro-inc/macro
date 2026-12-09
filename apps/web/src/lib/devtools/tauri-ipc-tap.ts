import type { InvokeArgs, InvokeOptions } from '@tauri-apps/api/core';
import { Result } from 'neverthrow';
import { devtoolsActive, devtoolsEvent } from './registry';

/** The devtools source of the native side: Tauri IPC calls and native state. */
export const NATIVE_SOURCE = 'native';

/**
 * The data of an `invoke` event: one Tauri IPC call. It holds the names and
 * the size of the arguments, never their values.
 */
export type InvokeEventData = {
  cmd: string;
  /** From the call to its answer. */
  ms: number;
  ok: boolean;
  /** A short code or the error's name, never its message. `null` when `ok`. */
  error: string | null;
  /** The top-level argument names. Empty for binary or no arguments. */
  argKeys: string[];
  /**
   * The arguments as UTF-8 JSON, plus the bytes of binary values. `null`
   * when they have no JSON form.
   */
  argBytes: number | null;
};

/** The shape of `invoke` from `@tauri-apps/api/core`. */
export type TauriInvoke = <Answer>(
  cmd: string,
  args?: InvokeArgs,
  options?: InvokeOptions
) => Promise<Answer>;

const ENCODER = new TextEncoder();

const isBinary = (value: unknown): value is ArrayBuffer | ArrayBufferView =>
  value instanceof ArrayBuffer || ArrayBuffer.isView(value);

/** `args` as JSON without its binary values, and the bytes those hold. */
const measureJson = Result.fromThrowable((args: Record<string, unknown>) => {
  let binaryBytes = 0;
  const json = JSON.stringify(args, (_key, value: unknown) => {
    if (!isBinary(value)) return value;
    binaryBytes += value.byteLength;
    return undefined;
  });
  return binaryBytes + ENCODER.encode(json).length;
});

function describeArgs(
  args: InvokeArgs | undefined
): Pick<InvokeEventData, 'argKeys' | 'argBytes'> {
  // Also `null`, which the type forbids and an untyped caller can still pass.
  if (!args) return { argKeys: [], argBytes: 0 };
  if (isBinary(args)) return { argKeys: [], argBytes: args.byteLength };
  // An array is a raw body: one byte for each number.
  if (Array.isArray(args)) return { argKeys: [], argBytes: args.length };
  return {
    argKeys: Object.keys(args),
    argBytes: measureJson(args).unwrapOr(null),
  };
}

/**
 * What kind of failure a rejection is. A command's own message can quote
 * what it failed on, so only the two kinds that Tauri itself reports get a
 * code.
 */
function errorCode(error: unknown): string {
  if (error instanceof Error) return error.name || 'Error';
  if (typeof error !== 'string') return 'rejected';
  // An older native binary that runs a newer web bundle lacks the command.
  if (/^Command \S+ not found$/.test(error)) return 'command not found';
  if (error.includes(' not allowed')) return 'not allowed';
  return 'rejected';
}

/**
 * Wraps Tauri's `invoke` so each call reports an `invoke` event to the
 * `native` source while devtools records. The caller gets the answer or the
 * rejection of `invoke` itself.
 */
export function tapInvoke(invoke: TauriInvoke): TauriInvoke {
  // The call's own argument list goes on, so `invoke` cannot tell the
  // wrapper from its caller.
  return async <Answer>(...call: Parameters<TauriInvoke>): Promise<Answer> => {
    if (!devtoolsActive()) return invoke<Answer>(...call);

    const [cmd, args] = call;
    const started = performance.now();
    // After the answer, so measuring the arguments does not delay the call.
    const report = (error: string | null) => {
      const data: InvokeEventData = {
        cmd,
        ms: Math.round((performance.now() - started) * 10) / 10,
        ok: error === null,
        error,
        ...describeArgs(args),
      };
      devtoolsEvent(NATIVE_SOURCE, 'invoke', data, data.ok ? 'info' : 'error');
    };

    let answer: Answer;
    try {
      answer = await invoke<Answer>(...call);
    } catch (error) {
      report(errorCode(error));
      throw error;
    }
    report(null);
    return answer;
  };
}
