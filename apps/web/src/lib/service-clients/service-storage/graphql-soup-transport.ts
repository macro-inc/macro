import { ENABLE_BEARER_TOKEN_AUTH } from '@core/constant/featureFlags';
import { fetchToken } from '@core/util/fetchWithToken';
import { platformFetch } from '@core/util/platformFetch';
import { ThrownResultError } from '@core/util/result';
import { type Span, Telemetry } from '@macro-inc/observability';
import { getMacroApiToken } from '@service-auth/fetch';
import { type DocumentNode, parse, print, visit } from 'graphql';
import { mailCacheProfile } from './mail-cache-profile';

function mergeHeaders(...headers: Array<HeadersInit | undefined>): Headers {
  const result = new Headers();
  for (const source of headers) {
    if (!source) continue;
    new Headers(source).forEach((value, key) => result.set(key, value));
  }
  return result;
}

async function authorizedDssGraphqlFetch(
  input: RequestInfo | URL,
  init?: RequestInit
): Promise<Response> {
  const parent = Telemetry.captureContext();
  if (ENABLE_BEARER_TOKEN_AUTH) {
    const apiToken = await getMacroApiToken();
    return await platformFetch(input, {
      ...init,
      headers: mergeHeaders(init?.headers, {
        Authorization: `Bearer ${apiToken}`,
      }),
    });
  }

  const fetchWithCredentials = () =>
    platformFetch(input, { ...init, credentials: 'include' });

  let response = await fetchWithCredentials();
  if (response.status !== 401) return response;

  const tokenResult = await parent.run(() => fetchToken(init?.signal));
  if (tokenResult.isErr()) {
    if (init?.signal?.aborted)
      throw (
        init.signal.reason ?? new DOMException('Request aborted', 'AbortError')
      );
    if (tokenResult.error.some((error) => error.code === 'UNAUTHORIZED'))
      return response;
    // A stalled refresh is a retryable transport failure, not proof that the
    // session expired. Do not turn it back into the original HTTP 401.
    throw new ThrownResultError(tokenResult.error);
  }

  response = await fetchWithCredentials();
  return response;
}

let soupProjectionServerSupported = true;

/** Whether this session has confirmed that the server accepts projection fields. */
export function graphqlSoupProjectionSupported(): boolean {
  return soupProjectionServerSupported;
}

/** Removes the client-only `@cacheOnly` directive from a parsed document. */
export function stripGraphqlSoupClientDirectives(
  document: DocumentNode
): DocumentNode {
  return visit(document, {
    Directive(node) {
      return node.name.value === 'cacheOnly' ? null : undefined;
    },
  });
}

/** Removes client-only directives from a document before network transport. */
export function graphqlSoupTransportDocument(query: string): string {
  return print(stripGraphqlSoupClientDirectives(parse(query)));
}

function graphqlSoupTransportRequest(
  init: RequestInit | undefined
): RequestInit | undefined {
  if (typeof init?.body !== 'string') return init;
  try {
    const payload: unknown = JSON.parse(init.body);
    if (
      payload === null ||
      typeof payload !== 'object' ||
      !('query' in payload) ||
      typeof payload.query !== 'string' ||
      !payload.query.includes('@cacheOnly')
    ) {
      return init;
    }
    return {
      ...init,
      body: JSON.stringify({
        ...payload,
        query: graphqlSoupTransportDocument(payload.query),
      }),
    };
  } catch {
    return init;
  }
}

/** Removes only the additive cache metadata field for a legacy-server retry. */
function legacySoupProjectionDocument(query: string): string {
  return print(
    visit(parse(query), {
      Field(node) {
        return node.name.value === 'cacheProjection' ? null : undefined;
      },
    })
  );
}

function legacyProjectionRequest(
  init: RequestInit | undefined
): RequestInit | undefined {
  if (typeof init?.body !== 'string') return;
  try {
    const payload: unknown = JSON.parse(init.body);
    if (
      payload === null ||
      typeof payload !== 'object' ||
      !('query' in payload) ||
      typeof payload.query !== 'string' ||
      !payload.query.includes('cacheProjection')
    ) {
      return;
    }
    return {
      ...init,
      body: JSON.stringify({
        ...payload,
        query: legacySoupProjectionDocument(payload.query),
      }),
    };
  } catch {
    return;
  }
}

// Matches the JSON-encoded body, where the field's quotes are escaped.
const LEGACY_PROJECTION_ERROR_TEXT =
  /(?:Cannot query|Unknown) field \\?["']cacheProjection/;

async function isLegacyProjectionValidationError(
  response: Response
): Promise<boolean> {
  try {
    // Every projection response passes through here and urql parses the body
    // again, so only parse one whose text names the rejected field.
    const text = await response.clone().text();
    if (!LEGACY_PROJECTION_ERROR_TEXT.test(text)) return false;
    const payload: unknown = JSON.parse(text);
    if (
      payload === null ||
      typeof payload !== 'object' ||
      !('errors' in payload)
    ) {
      return false;
    }
    const errors = payload.errors;
    return (
      Array.isArray(errors) &&
      errors.some(
        (error) =>
          error !== null &&
          typeof error === 'object' &&
          'message' in error &&
          typeof error.message === 'string' &&
          /(?:Cannot query|Unknown) field ["']cacheProjection["']/.test(
            error.message
          )
      )
    );
  } catch {
    return false;
  }
}

// Browsers refuse a keepalive request once the page's pending keepalive bodies
// would pass 64 KiB, with the same TypeError a network failure gives, so a
// refusal cannot be told apart and resent safely. This transport keeps its own
// keepalive bodies under a share of that, leaving the rest to the page's other
// keepalive senders, and sends a request that would not fit as an ordinary one.
const KEEPALIVE_BUDGET_BYTES = 48 * 1024;
let pendingKeepaliveBytes = 0;

async function sendWithinKeepaliveBudget(
  span: Span,
  init: RequestInit | undefined,
  send: (init: RequestInit | undefined) => Promise<Response>
): Promise<Response> {
  if (!init?.keepalive) return send(init);
  const size =
    typeof init.body === 'string'
      ? new TextEncoder().encode(init.body).byteLength
      : undefined;
  if (
    size === undefined ||
    pendingKeepaliveBytes + size > KEEPALIVE_BUDGET_BYTES
  ) {
    span.setAttr('graphql.keepalive', false);
    return send({ ...init, keepalive: false });
  }
  span.setAttr('graphql.keepalive', true);
  pendingKeepaliveBytes += size;
  try {
    return await send(init);
  } finally {
    pendingKeepaliveBytes -= size;
  }
}

/** A transport response and when its headers arrived. */
export type GraphqlTransportResponse = {
  response: Response;
  /** `performance.now()` when the returned response's headers arrived. */
  headersAt: number;
};

/**
 * Sends a GraphQL request with trace headers, retrying once without
 * projection fields for a server that rejects them.
 */
export async function sendGraphqlTransportRequest(
  span: Span,
  input: RequestInfo | URL,
  init: RequestInit | undefined
): Promise<GraphqlTransportResponse> {
  const started = performance.now();
  try {
    const traceHeaders: Record<string, string> = {};
    span.injectTraceHeaders(traceHeaders);
    const requestInit = graphqlSoupTransportRequest(init);
    const mail = await mailCacheProfile();
    span.setAttr('mail.cache_profile', mail.profile);
    span.setAttr('mail.cache_profile_outcome', mail.outcome);
    // Links this request, and a queued mutation attempt above it, to the
    // server's request and `graphql.execute` spans.
    const transportInit: RequestInit = {
      ...requestInit,
      headers: mergeHeaders(requestInit?.headers, traceHeaders, {
        'x-macro-mail-cache-profile': mail.profile,
      }),
    };
    span.event('request_dispatch');
    const response = await sendWithinKeepaliveBudget(
      span,
      transportInit,
      (request) => span.run(() => authorizedDssGraphqlFetch(input, request))
    );
    const headersAt = performance.now();
    span.setAttr('graphql.response_headers_ms', headersAt - started);
    span.setAttr('http.response.status_code', response.status);
    span.event('response_headers');
    if (
      typeof transportInit?.body !== 'string' ||
      !transportInit.body.includes('cacheProjection')
    ) {
      return { response, headersAt };
    }

    // This includes body delivery and the text scan, not just validation CPU.
    const inspectStarted = performance.now();
    const legacy = await isLegacyProjectionValidationError(response);
    span.setAttr(
      'graphql.response_inspection_ms',
      performance.now() - inspectStarted
    );
    span.event('response_inspected');
    const legacyInit = legacy
      ? legacyProjectionRequest(transportInit)
      : undefined;
    span.setAttr('graphql.legacy_retry', legacyInit !== undefined);
    if (legacyInit === undefined) return { response, headersAt };

    // A mixed deployment remains network-correct: retry without the additive
    // metadata field and suppress v2 local authority for this session. Backfill
    // still refuses to checkpoint missing required Document supplements.
    soupProjectionServerSupported = false;
    const retried = await sendWithinKeepaliveBudget(
      span,
      legacyInit,
      (request) => span.run(() => authorizedDssGraphqlFetch(input, request))
    );
    return { response: retried, headersAt: performance.now() };
  } catch (error) {
    // Transport errors may contain query URLs; record a category only.
    span.setAttr('graphql.transport_failed', true);
    throw error;
  }
}
