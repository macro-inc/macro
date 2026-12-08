import { toast } from '@core/component/Toast/Toast';
import { CombinedError } from '@urql/core';

/** Codes a server gives a write it refused on purpose, with a message for people. */
const REFUSAL_CODES: readonly string[] = [
  'BAD_REQUEST',
  'FORBIDDEN',
  'CONFLICT',
  'NOT_FOUND',
];

/**
 * A queued property write the server refused, as the cache settled it: the
 * server's message and `extensions.code`.
 */
export class PropertyWriteRefused extends Error {
  constructor(
    message: string,
    readonly code: string | undefined
  ) {
    super(message);
    this.name = 'PropertyWriteRefused';
  }
}

/** urql's prefix on a GraphQL error's message. */
const GRAPHQL_PREFIX = /^\[GraphQL\]\s*/;

function refusalText(code: unknown, message: string | undefined) {
  if (typeof code !== 'string' || !REFUSAL_CODES.includes(code)) return;
  const text = message?.replace(GRAPHQL_PREFIX, '').trim();
  return text || undefined;
}

/**
 * What the server said when it refused a property write on purpose (a task
 * can have one agent, an agent the person can't use), to show the person. A
 * fault, a network failure or an uncoded error has none.
 */
export function propertySaveRefusal(error: unknown): string | undefined {
  if (error instanceof PropertyWriteRefused) {
    return refusalText(error.code, error.message);
  }
  if (!(error instanceof CombinedError) || error.networkError) return;
  const [first] = error.graphQLErrors;
  return refusalText(first?.extensions?.code, first?.message);
}

/**
 * Tells the person a property save failed: in the server's words when it
 * refused the write on purpose, else generically.
 */
export function reportPropertySaveFailure(error: Error): void {
  console.error('Failed to save properties', error);
  toast.failure(propertySaveRefusal(error) ?? 'Failed to save properties');
}
