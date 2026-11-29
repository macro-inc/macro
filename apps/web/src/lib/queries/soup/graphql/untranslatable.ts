import { type AttributedError, Telemetry } from '@macro-inc/observability';
import type { SoupAstItemsQueryArgs } from '../items';
import { makeGraphqlGroupedSoupInput, makeGraphqlSoupInput } from './ast';
import { UnsupportedGraphqlSoupError } from './filter-ast';

type SoupListRequest = Pick<
  SoupAstItemsQueryArgs,
  'params' | 'body' | 'groupBy'
>;

const MAX_REASON_LENGTH = 120;
/** Bounds the per-session set of reasons already logged. */
const MAX_LOGGED_REASONS = 200;

/**
 * A Soup list whose input could not be built, because its filters hold a
 * value GraphQL Soup cannot read. Soup lists read only GraphQL, so the list
 * shows this as its error state. Its message and attributes hold the
 * compiler's fixed reason, never a filter value.
 */
export class UntranslatableSoupListError
  extends Error
  implements AttributedError
{
  override readonly name = 'UntranslatableSoupListError';
  readonly telemetryAttributes: { 'soup.untranslatable.reason': string };

  constructor(reason: string) {
    super(`GraphQL Soup cannot translate this list: ${reason}`);
    this.telemetryAttributes = { 'soup.untranslatable.reason': reason };
  }
}

/** The list error for an input the compiler refused. */
export function untranslatableSoupInput(
  error: UnsupportedGraphqlSoupError
): UntranslatableSoupListError {
  return new UntranslatableSoupListError(
    error.reason.slice(0, MAX_REASON_LENGTH)
  );
}

/**
 * Why a REST-shaped request has no GraphQL translation, or undefined when it
 * has one.
 */
export function untranslatableSoupList(
  args: SoupListRequest
): UntranslatableSoupListError | undefined {
  try {
    if (args.groupBy) {
      makeGraphqlGroupedSoupInput({
        params: args.params,
        body: args.body,
        groupBy: args.groupBy,
      });
    } else {
      makeGraphqlSoupInput({ params: args.params, body: args.body });
    }
    return undefined;
  } catch (error) {
    return error instanceof UnsupportedGraphqlSoupError
      ? untranslatableSoupInput(error)
      : new UntranslatableSoupListError('translator error');
  }
}

const loggedReasons = new Set<string>();

/** Logs each distinct reason once per session. */
export function reportUntranslatableSoupList(
  error: UntranslatableSoupListError
): void {
  const reason = error.telemetryAttributes['soup.untranslatable.reason'];
  if (loggedReasons.has(reason) || loggedReasons.size >= MAX_LOGGED_REASONS)
    return;
  loggedReasons.add(reason);
  Telemetry.error(error, { surface: 'soup-list' });
}

/** Test seam: forget which reasons were already logged this session. */
export function resetUntranslatableSoupListLog(): void {
  loggedReasons.clear();
}
