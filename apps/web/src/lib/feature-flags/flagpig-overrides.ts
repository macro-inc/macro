import { err, ok, okAsync, type Result, ResultAsync } from 'neverthrow';
import { z } from 'zod';

/**
 * flagPig's override API (`tooling/flagpig`), for devtools' Flags tab: read
 * every declared flag with where its value comes from, flip one, and save,
 * clear or revert the overrides. Overrides live only in flagPig, saved to
 * the checkout's git-ignored `feature-flags.json.local`; the web app and the
 * local services all read flagPig, so they all follow a flip.
 *
 * Plain `fetch`, as in `flagpig-source.ts`: a local tool, not a service.
 */

const FLAG_DETAIL = z.object({
  enabled: z.boolean(),
  /** `override`: flipped in flagPig; `declared`: `feature-flags.json`'s `local`. */
  source: z.enum(['declared', 'override']),
  /** The declared `local` value. */
  local: z.boolean(),
  description: z.string().optional(),
  /** The override saved in the overrides file, if any. */
  saved: z.boolean().optional(),
});

const OVERRIDES_STATE = z.object({
  /** The overrides file's path on the stack's machine. */
  file: z.string(),
  overrides: z.record(z.string(), z.boolean()),
  /** Whether the served overrides differ from the saved ones. */
  unsaved: z.boolean(),
  /** Why flagPig refused the file when it last changed. */
  error: z.string().optional(),
});

const FLAGS_DETAIL = OVERRIDES_STATE.extend({
  flags: z.record(z.string(), FLAG_DETAIL),
});

export type FlagPigFlag = z.infer<typeof FLAG_DETAIL>;
export type FlagPigFlags = z.infer<typeof FLAGS_DETAIL>;
export type FlagPigOverrides = z.infer<typeof OVERRIDES_STATE>;

export type FlagPigError = { kind: 'unreachable' | 'refused'; message: string };

type Fetch = (url: string, init: RequestInit) => Promise<Response>;

const TIMEOUT_MS = 5_000;

function callFlagPig<T>(
  host: string,
  method: string,
  path: string,
  schema: z.ZodType<T>,
  fetchFn: Fetch,
  body?: unknown
): ResultAsync<T, FlagPigError> {
  const request = fetchFn(`${host}${path}`, {
    method,
    headers:
      body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(TIMEOUT_MS),
  });
  return ResultAsync.fromPromise(
    request,
    (error): FlagPigError => ({
      kind: 'unreachable',
      message: `flagPig is not answering at ${host} (${String(error)})`,
    })
  )
    .andThen((response) =>
      // A body that is not JSON reads as none: the status still decides.
      ResultAsync.fromPromise(
        response.json() as Promise<unknown>,
        () => undefined
      )
        .orElse(() => okAsync<unknown, never>(undefined))
        .map((data) => ({ response, data }))
    )
    .andThen(({ response, data }): Result<T, FlagPigError> => {
      if (!response.ok) {
        const reason = z.object({ error: z.string() }).safeParse(data);
        return err({
          kind: 'refused',
          message: reason.success
            ? reason.data.error
            : `${method} ${path}: ${response.status}`,
        });
      }
      const parsed = schema.safeParse(data);
      if (!parsed.success) {
        return err({
          kind: 'refused',
          message: `flagPig answered ${method} ${path} with an unexpected shape`,
        });
      }
      return ok(parsed.data);
    });
}

const defaultFetch: Fetch = (url, init) => fetch(url, init);

/** flagPig's override API at `host` (`SERVER_HOSTS.flagpig`). */
export function flagPigOverridesClient(host: string, fetchFn = defaultFetch) {
  const run = <T>(
    method: string,
    path: string,
    schema: z.ZodType<T>,
    body?: unknown
  ) => callFlagPig(host, method, path, schema, fetchFn, body);
  const flagPath = (key: string) => `/api/flags/${encodeURIComponent(key)}`;
  const ignored = z.unknown();

  return {
    /** Every declared flag, its value and origin, and the overrides file's state. */
    flags: () => run('GET', '/api/flags?detail=1', FLAGS_DETAIL),
    /** Override `key` (unsaved), or drop its override with `null`. */
    setOverride: (key: string, value: boolean | null) =>
      value === null
        ? run('POST', `${flagPath(key)}/reset`, ignored)
        : run('PUT', flagPath(key), ignored, { enabled: value }),
    /** Write the served overrides to the overrides file. */
    save: () => run('POST', '/api/overrides/save', OVERRIDES_STATE),
    /** Drop every override (unsaved until a save). */
    clear: () => run('POST', '/api/overrides/clear', OVERRIDES_STATE),
  };
}

export type FlagPigOverridesClient = ReturnType<typeof flagPigOverridesClient>;
