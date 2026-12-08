import { fetchWithToken } from '@core/util/fetchWithToken';
import { Telemetry } from '@macro-inc/observability';
import { err, ok, type Result } from 'neverthrow';
import { match } from 'ts-pattern';
import type { RequestFailure } from '../context/agent-requests-context';

/** The viewer the client serves; `signal` aborts when that viewer changes. */
export type RequestScope = {
  isCurrent: () => boolean;
  signal: AbortSignal;
};

/**
 * Routes under `root` that answer with a request's live state: a read, and
 * answers posted to it. Bodies carry ids only. Each call is a span named for
 * it, recording the request id and the outcome, never the body.
 */
export function createStateRoutes<State extends { status: string }>(options: {
  root: string;
  headers: Record<string, string>;
  scope: RequestScope;
  /** The body as the state of `requestId`, which not every route repeats. */
  decode: (body: unknown, requestId: string) => State | undefined;
}) {
  const isCurrent = () =>
    !options.scope.signal.aborted && options.scope.isCurrent();
  async function request(
    requestId: string,
    path: string,
    method: 'GET' | 'POST',
    body?: object
  ): Promise<Result<State, RequestFailure>> {
    if (!isCurrent()) return err('failed');
    const response = await fetchWithToken<Record<string, unknown>>(
      `${options.root}${path}`,
      {
        method,
        headers: { 'Content-Type': 'application/json', ...options.headers },
        body: body ? JSON.stringify(body) : undefined,
        signal: options.scope.signal,
        retry: { maxTries: 1 },
      }
    );
    if (!isCurrent()) return err('failed');
    if (response.isErr())
      return err(
        match(response.error[0]?.code)
          .returnType<RequestFailure>()
          .with('FORBIDDEN', () => 'forbidden')
          .with('NOT_FOUND', 'GONE', () => 'gone')
          .with('CONFLICT', () => 'conflict')
          .otherwise(() => 'failed')
      );
    const state = options.decode(response.value, requestId);
    return state ? ok(state) : err('failed');
  }
  /** `path` under the root, as the span `name`, for `requestId`. */
  function call(
    name: string,
    requestId: string,
    path: string,
    method: 'GET' | 'POST',
    body?: object
  ): Promise<Result<State, RequestFailure>> {
    return Telemetry.span(name, async (span) => {
      span.setAttr('agent_requests.request_id', requestId);
      const result = await request(requestId, path, method, body);
      if (result.isErr()) {
        span.setAttr('agent_requests.failure', result.error);
        span.error(`${name} failed`);
      } else {
        span.setAttr('agent_requests.status', result.value.status);
      }
      return result;
    });
  }
  return { call };
}

/** A request id as a path segment. */
export const requestPath = (requestId: string) =>
  `/${encodeURIComponent(requestId)}`;
