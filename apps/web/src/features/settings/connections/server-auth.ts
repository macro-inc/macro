import { ThrownResultError } from '@core/util/result';
import type { ServerAuth, ServerAuthInput } from '@queries/connectors';

export type ServerAuthMode = 'oauth' | 'apiKey';

/**
 * Builds the `auth` payload for adding a custom MCP server. Returns `undefined`
 * in OAuth mode to keep the default wire payload backwards-compatible.
 */
export function buildServerAuthInput(
  mode: ServerAuthMode,
  apiKey: string,
  headerName: string
): ServerAuthInput | undefined {
  if (mode === 'oauth') return undefined;
  return buildApiKeyAuthInput(apiKey, headerName);
}

/**
 * Builds an API-key `ServerAuthInput` payload, omitting `headerName` when empty
 * so the server sends `Authorization: Bearer <apiKey>`.
 */
export function buildApiKeyAuthInput(
  apiKey: string,
  headerName: string
): ServerAuthInput {
  const trimmedHeader = headerName.trim();
  return trimmedHeader
    ? { type: 'apiKey', apiKey: apiKey.trim(), headerName: trimmedHeader }
    : { type: 'apiKey', apiKey: apiKey.trim() };
}

/**
 * Subtitle shown under a custom MCP server row. Appends the non-secret auth
 * summary for API-key servers without adding extra chips beside the name.
 */
export function serverDescription(
  subtitle: string,
  auth: ServerAuth | undefined
): string {
  if (auth?.type !== 'apiKey') return subtitle;
  return auth.headerName
    ? `${subtitle} · API key (${auth.headerName})`
    : `${subtitle} · API key`;
}

/**
 * Extracts a server-provided 400 validation error message when present, falling
 * back to `fallback` for network or 5xx failures.
 */
export function serverErrorMessage(error: unknown, fallback: string): string {
  if (!(error instanceof ThrownResultError)) return fallback;
  const badRequest = error.errors.find(
    (item) => item.code === 'HTTP_ERROR' && item.status === 400
  );
  const message = badRequest?.message.trim();
  if (!message || message.startsWith('HTTP error!')) return fallback;
  return message;
}
