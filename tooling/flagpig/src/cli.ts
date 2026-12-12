// `just flagpig ...`: read and change a running flagPig over its HTTP API.
// Non-interactive, one command per call; `--json` prints the API's answer.
//   bun tooling/flagpig/src/cli.ts [--url http://localhost:8486] [--json] <command>
// flagPig serves only the flags declared in feature-flags.json: declare a new
// one there. Exit codes: 0 done, 1 refused (undeclared flag),
// 2 usage error, 3 flagPig not answering.

export const USAGE = `usage: flagpig [--json] <command>
  list                     every declared flag: value, source, declared local value
  get <key>                one flag (exit 1 if it isn't declared)
  set <key> on|off         override a flag now (unsaved: gone at the next start)
  unset <key>              drop a flag's override: back to its declared local value
  save                     write the overrides to feature-flags.json.local
  clear                    drop every override (unsaved until save)
  revert                   drop unsaved changes: back to the saved overrides
  status                   health, counts and the overrides file
  url                      the dashboard's URL`;

export const EXIT = { ok: 0, refused: 1, usage: 2, unreachable: 3 } as const;

export class CliError extends Error {
  constructor(
    message: string,
    readonly code: number
  ) {
    super(message);
  }
}

export type Command =
  | { kind: 'list' | 'status' | 'url' | 'save' | 'clear' | 'revert' }
  | { kind: 'get' | 'unset'; key: string }
  | { kind: 'set'; key: string; enabled: boolean };

const usage = (why?: string) => new CliError(why ? `${why}\n${USAGE}` : USAGE, EXIT.usage);

/** `on`/`off` in any case; anything else is refused. */
function onOff(word: string | undefined): boolean {
  const value = word?.toLowerCase();
  if (value === 'on') return true;
  if (value === 'off') return false;
  throw usage(`expected on or off, got ${word ?? 'nothing'}`);
}

export function parse(args: string[]): Command {
  const [verb, ...rest] = args;
  const arity = (n: number) => {
    if (rest.length !== n) throw usage(`${verb} takes ${n} argument${n === 1 ? '' : 's'}`);
  };
  switch (verb) {
    case 'list':
    case 'status':
    case 'url':
    case 'save':
    case 'clear':
    case 'revert':
      arity(0);
      return { kind: verb };
    case 'get':
    case 'unset':
      arity(1);
      return { kind: verb, key: rest[0] };
    case 'set':
      arity(2);
      return { kind: verb, key: rest[0], enabled: onOff(rest[1]) };
    default:
      throw usage(verb ? `unknown command ${verb}` : undefined);
  }
}

type Json = Record<string, unknown>;
type FlagDetail = {
  enabled: boolean;
  source: string;
  local?: boolean;
  saved?: boolean;
  description?: string;
  sdkExperimental?: string[];
};

/** ` (saved)`, ` (unsaved)`, or for a saved override now dropped, ` (saved on, unsaved)`. */
function savedText(flag: FlagDetail): string {
  const overridden = flag.source === 'override';
  if (flag.saved === undefined) return overridden ? ' (unsaved)' : '';
  if (overridden && flag.saved === flag.enabled) return ' (saved)';
  return ` (saved ${onOffText(flag.saved)}, unsaved)`;
}

async function call(base: string, method: string, path: string, body?: unknown): Promise<Json> {
  const response = await fetch(new URL(path, base), {
    method,
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  }).catch((error: Error) => {
    throw new CliError(`flagPig is not answering at ${base} (${error.message}); is the stack up?`, EXIT.unreachable);
  });
  const data = (await response.json().catch(() => ({}))) as Json;
  if (!response.ok) throw new CliError(String(data.error ?? `${method} ${path}: ${response.status}`), EXIT.refused);
  return data;
}

const onOffText = (enabled: unknown) => (enabled ? 'on' : 'off');

async function flags(base: string): Promise<{ flags: Record<string, FlagDetail> }> {
  return (await call(base, 'GET', 'api/flags?detail=1')) as never;
}

/** Runs `command`; returns the JSON answer and its text form. */
export async function run(
  base: string,
  dashboard: string,
  command: Command
): Promise<{ json: unknown; text: string }> {
  const flag = (key: string) => `api/flags/${encodeURIComponent(key)}`;
  switch (command.kind) {
    case 'list': {
      const data = await flags(base);
      const width = Math.max(4, ...Object.keys(data.flags).map((key) => key.length));
      const lines = Object.entries(data.flags).map(([key, f]) => {
        const sdk = f.sdkExperimental?.length
          ? `  sdk @experimental (${f.sdkExperimental.length})`
          : '';
        return `${key.padEnd(width)}  ${onOffText(f.enabled).padEnd(3)}  ${f.source.padEnd(8)}  local ${onOffText(f.local)}${savedText(f)}${sdk}`;
      });
      return { json: data, text: lines.join('\n') };
    }
    case 'get': {
      const found = (await flags(base)).flags[command.key];
      if (!found) throw new CliError(`${command.key} is not declared in feature-flags.json`, EXIT.refused);
      const json = { key: command.key, ...found };
      const summary = `${command.key} ${onOffText(found.enabled)} (${found.source}; local ${onOffText(found.local)})${savedText(found)}`;
      const text = found.sdkExperimental?.length
        ? `${summary}\nsdk @experimental: ${found.sdkExperimental.join(', ')}`
        : summary;
      return { json, text };
    }
    case 'set': {
      const json = await call(base, 'PUT', flag(command.key), { enabled: command.enabled });
      return { json, text: `${command.key} ${onOffText(command.enabled)} (unsaved; \`flagpig save\` keeps it)` };
    }
    case 'unset': {
      const json = await call(base, 'POST', `${flag(command.key)}/reset`);
      return { json, text: `${command.key} ${onOffText(json.enabled)} (${json.source})` };
    }
    case 'save':
    case 'clear':
    case 'revert': {
      const json = await call(base, 'POST', `api/overrides/${command.kind}`);
      const count = Object.keys(json.overrides as Json).length;
      const done = { save: `saved ${count} override(s) to ${json.file}`, clear: 'cleared every override', revert: `back to the ${count} saved override(s)` };
      return { json, text: `${done[command.kind]}${json.unsaved ? ' (unsaved; `flagpig save` keeps it)' : ''}` };
    }
    case 'status': {
      const s = await call(base, 'GET', 'api/status');
      const text = [
        `flagPig at ${base} (dashboard ${dashboard})`,
        `${s.flags} declared flags, ${s.on} on`,
        `sources: ${Object.entries(s.bySource as Json).map(([k, n]) => `${n} ${k}`).join(', ')}`,
        `overrides file: ${s.file}${s.unsaved ? ' (unsaved changes)' : ''}`,
        ...(s.error ? [`overrides file refused: ${s.error}`] : []),
        ...(s.warning ? [`warning: ${s.warning}`] : []),
      ].join('\n');
      return { json: { ...s, url: base, dashboard }, text };
    }
    case 'url':
      return { json: { url: base, dashboard }, text: dashboard };
  }
}

/** Splits `--json`, `--url <base>` and `--dashboard <url>` from the command. */
export function options(args: string[]): { json: boolean; base: string; dashboard?: string; rest: string[] } {
  let json = false;
  let base = 'http://localhost:8486/';
  let dashboard: string | undefined;
  const rest: string[] = [];
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === '--json') json = true;
    else if (arg === '--url' || arg === '--dashboard') {
      const value = args[++i];
      if (!value) throw usage(`${arg} needs a URL`);
      if (arg === '--url') base = `${value.replace(/\/$/, '')}/`;
      else dashboard = value;
    } else rest.push(arg);
  }
  return { json, base, dashboard, rest };
}

if (import.meta.main) {
  let json = process.argv.includes('--json');
  try {
    const parsed = options(process.argv.slice(2));
    json = parsed.json;
    const result = await run(parsed.base, parsed.dashboard ?? parsed.base, parse(parsed.rest));
    console.log(json ? JSON.stringify(result.json, null, 2) : result.text);
  } catch (error) {
    const code = error instanceof CliError ? error.code : EXIT.refused;
    const message = (error as Error).message;
    if (json) console.log(JSON.stringify({ error: message, exit: code }));
    else console.error(message);
    process.exit(code);
  }
}
