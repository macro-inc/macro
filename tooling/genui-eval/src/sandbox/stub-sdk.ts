/**
 * What a program imports as '@macro-inc/sdk' in the eval: `Macro` builds the
 * stubbed client the runner installs, and the error classes match the SDK's.
 */
export class MacroError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'MacroError';
  }
}

export class MacroApiError extends MacroError {
  constructor(
    readonly status: number,
    readonly data: unknown,
  ) {
    const detail = typeof data === 'string' ? data.trim() : '';
    const shown = detail.length > 500 ? `${detail.slice(0, 500)}…` : detail;
    super(shown ? `Macro API error ${status}: ${shown}` : `Macro API error ${status}`);
    this.name = 'MacroApiError';
  }
}

/** Set by the runner before the program loads. */
export const installed: { macro: unknown } = { macro: undefined };

export class Macro {
  constructor(_options?: unknown) {
    // biome-ignore lint/correctness/noConstructorReturn: the stub hands out the runner's client.
    return installed.macro as Macro;
  }
}

export type CodeContext = Record<string, unknown>;
export type CodeExecution = unknown;
export type MacroOpts = Record<string, unknown>;
