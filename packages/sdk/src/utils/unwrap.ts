import { match, P } from 'ts-pattern';

/** Base for every error the SDK throws. */
export class MacroError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'MacroError';
  }
}

/** Longest server explanation copied into an error message. */
const MAX_DETAIL_LENGTH = 500;

/** The server's explanation in an error body: its text, `message` or `error`. */
function errorDetail(data: unknown): string {
  const detail = match(data)
    .with(P.string, (text) => text)
    .with({ message: P.string }, ({ message }) => message)
    .with({ error: P.string }, ({ error }) => error)
    .otherwise(() => '')
    .trim();
  return detail.length > MAX_DETAIL_LENGTH
    ? `${detail.slice(0, MAX_DETAIL_LENGTH)}…`
    : detail;
}

/**
 * A non-2xx HTTP response (Macro API, or a raw fetch like presigned downloads).
 * The message includes the server's explanation, such as a validation error,
 * and `data` holds the parsed error body.
 */
export class MacroApiError extends MacroError {
  constructor(
    readonly status: number,
    readonly data: unknown,
  ) {
    const detail = errorDetail(data);
    super(
      detail
        ? `Macro API error ${status}: ${detail}`
        : `Macro API error ${status}`,
    );
    this.name = 'MacroApiError';
  }
}

/**
 * A 403: the caller lacks the access the request needs. Most often the user
 * can view the item but not edit it.
 *
 * Agents: tell the user they can only view the item and offer to ask its owner
 * for edit access. Request it only with the user's go-ahead, by calling
 * `access.request('edit')` on the item (for example
 * `macro.initiatives.byId(id).access.request('edit')`); never request access
 * on your own. The request grants nothing: report that it is pending and who
 * reviews it (`access.state()` returns the `owner`), and do not claim the
 * write succeeded. Check `access.state()` later and retry the write only once
 * `accessLevel` allows it.
 *
 * The server does not say which item refused the write. A write that touches
 * two items, such as setting a task's Project (or another property that
 * references an item), needs edit access to both: read `access.state()` on
 * each and request access on the one whose `accessLevel` is below `edit`.
 */
export class MacroForbiddenError extends MacroApiError {
  constructor(data: unknown) {
    super(403, data);
    this.name = 'MacroForbiddenError';
  }
}

/**
 * A 429: the service, or the source behind it, asked to slow down.
 * `retryAfterSeconds` is how long it asked to wait, when it said; retry the
 * same call no sooner.
 */
export class MacroRateLimitedError extends MacroApiError {
  constructor(
    data: unknown,
    readonly retryAfterSeconds: number | undefined,
  ) {
    super(429, data);
    this.name = 'MacroRateLimitedError';
  }
}

/**
 * A 409 refusing a routine run's launch of a routine (run now, or arming a
 * once trigger): `code` is `cascade_cycle` when the routine is already part
 * of the run's chain of routines, `cascade_limit` when the chain reached a
 * limit (`reason`: `depth`, `fan_out`, `cascade_size`). Nothing started;
 * don't retry it from the same run.
 */
export class MacroRoutineCascadeError extends MacroApiError {
  constructor(
    data: unknown,
    /** `cascade_cycle` or `cascade_limit`. */
    readonly code: 'cascade_cycle' | 'cascade_limit',
    /** The cycle or limit. */
    readonly reason: string,
  ) {
    super(409, data);
    this.name = 'MacroRoutineCascadeError';
  }
}

/** A refused routine launch's 409 body, when it is one. */
function cascadeRefusal(data: unknown): MacroRoutineCascadeError | undefined {
  return match(data)
    .with(
      { code: P.union('cascade_cycle', 'cascade_limit'), reason: P.string },
      ({ code, reason }) => new MacroRoutineCascadeError(data, code, reason),
    )
    .otherwise(() => undefined);
}

/** The whole seconds a `Retry-After` header asks to wait, if it names any. */
function retryAfterSeconds(response: Response | undefined): number | undefined {
  const seconds = Number(response?.headers.get('Retry-After'));
  return Number.isFinite(seconds) && seconds > 0 ? seconds : undefined;
}

/** The API error class for a failed response. */
function apiError(
  status: number,
  data: unknown,
  response: Response | undefined,
): MacroApiError {
  return match(status)
    .returnType<MacroApiError>()
    .with(403, () => new MacroForbiddenError(data))
    .with(
      429,
      () => new MacroRateLimitedError(data, retryAfterSeconds(response)),
    )
    .with(409, () => cascadeRefusal(data) ?? new MacroApiError(409, data))
    .otherwise(() => new MacroApiError(status, data));
}

/** The API succeeded but the addressed entity doesn't exist in the result. */
export class MacroNotFoundError extends MacroError {
  constructor(message: string) {
    super(message);
    this.name = 'MacroNotFoundError';
  }
}

/**
 * Turn a hey-api `{ data, error, response? }` result into either the success
 * payload or a thrown MacroApiError (MacroForbiddenError for a 403,
 * MacroRateLimitedError for a 429).
 */
export function unwrap<TData, TError>(res: {
  data?: TData;
  error?: TError;
  response?: Response;
}): TData {
  if (res.error !== undefined)
    throw apiError(res.response?.status ?? 0, res.error, res.response);
  return res.data as TData;
}
