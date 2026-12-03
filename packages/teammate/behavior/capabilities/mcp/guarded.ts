/**
 * What a connected-app call is to the guards and the caps, the same in a
 * script's process (an early answer) and in the agent's relay (the one that
 * holds): which server names are well formed, the tool name the guards see,
 * and the check itself. Pure.
 */
import type { ConnectedAppKind } from '@macro-inc/sdk/generated/agent-harness';
import { type Guard, refusal } from '../../agent/guard.ts';
import type { McpCaps } from './config.ts';
import {
  type CallLedger,
  type Counts,
  capReached,
  counted,
  ownersDay,
} from './ledger.ts';

/**
 * The kinds of server the harness lists: `app`, an app Macro knows, and
 * `custom`, an MCP server the owner added by URL. Tied to the harness's spec.
 */
export const harnessKinds = [
  'app',
  'custom',
] as const satisfies readonly ConnectedAppKind[];

/** Every kind the harness's spec names is listed above: a new one fails the type-check here. */
const everyKind: Exclude<
  ConnectedAppKind,
  (typeof harnessKinds)[number]
> extends never
  ? true
  : never = true;
void everyKind;

/**
 * The kinds of server there are: the harness's, and `own`, a remote MCP
 * server the agent added itself, hosted by its own process. A new kind is one
 * more member here; the guards see each as `mcp:<kind>/<key>/<tool>`.
 */
export const serverKinds = [...harnessKinds, 'own'] as const;
export type ServerKind = (typeof serverKinds)[number];

export const isServerKind = (kind: string): kind is ServerKind =>
  serverKinds.some((known) => known === kind);

/** Why a server's key can't be used, or undefined: it is a path segment, so it can't climb out of one. */
export const badKey = (key: string): string | undefined => {
  if (key.trim() === '') return 'server.key: empty';
  if (key === '.' || key === '..' || /[/\\]/.test(key))
    return `server.key: "${key}" is not a server's key`;
  return undefined;
};

/**
 * The tool name the guards see: `mcp:<kind>/<key>/<tool>`, and the
 * server's name when known, so a mail server added by URL (whose key is an
 * id) is still seen as mail.
 */
export const guardedTool = (
  server: {
    readonly kind: ServerKind;
    readonly key: string;
    readonly name?: string;
  },
  tool: string
): string =>
  `mcp:${server.kind}/${server.key}/${tool}${server.name === undefined ? '' : ` (${server.name})`}`;

export type Check = {
  readonly guards: readonly Guard[];
  readonly cwd: string;
  readonly ledger: CallLedger;
  readonly caps: McpCaps;
  readonly timeZone: string;
  readonly now: Temporal.Instant;
};

/**
 * Whether a call may go: the guards first, then the caps. `count` adds it
 * to the ledger when it may (the agent's relay does; a script only asks).
 * A ledger that can't be read or written is `unknown`.
 */
export const admit = async (
  check: Check,
  call: {
    readonly server: {
      readonly kind: ServerKind;
      readonly key: string;
      readonly name?: string;
    };
    readonly tool: string;
    readonly input: Readonly<Record<string, unknown>>;
    readonly wake: string;
    readonly count: boolean;
  }
): Promise<
  | { readonly kind: 'admitted' }
  | { readonly kind: 'refused'; readonly reason: string }
  | { readonly kind: 'unknown'; readonly error: unknown }
> => {
  const guarded = refusal(check.guards, {
    tool: guardedTool(call.server, call.tool),
    input: call.input,
    cwd: check.cwd,
    environment: {},
  });
  if (guarded !== undefined) return { kind: 'refused', reason: guarded };
  const day = ownersDay(check.now, check.timeZone);
  const refuse = (counts: Counts) =>
    capReached(counts, check.caps, check.timeZone);
  try {
    const capped = call.count
      ? await check.ledger.take(day, counted(check.now, call.wake), refuse)
      : refuse(await check.ledger.count(day, call.wake));
    if (capped !== undefined) return { kind: 'refused', reason: capped };
  } catch (error) {
    return { kind: 'unknown', error };
  }
  return { kind: 'admitted' };
};
