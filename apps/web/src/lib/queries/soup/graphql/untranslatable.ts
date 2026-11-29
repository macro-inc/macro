import { type AttributedError, Telemetry } from '@macro-inc/observability';
import type { SoupAstItemsQueryArgs } from '../items';
import { makeGraphqlGroupedSoupInput, makeGraphqlSoupInput } from './ast';
import { UnsupportedGraphqlSoupError } from './filter-ast';

type SoupListRequest = Pick<
  SoupAstItemsQueryArgs,
  'params' | 'body' | 'groupBy'
>;

const MAX_REASON_LENGTH = 120;
/** Bounds the per-session set of shapes already logged. */
const MAX_LOGGED_SHAPES = 200;

/** Filter targets and request options; their values never enter telemetry. */
const SHAPE_KEYS = [
  'asf',
  'calf',
  'callf',
  'ccf',
  'cf',
  'chanf',
  'crma',
  'crmf',
  'cthf',
  'df',
  'eca',
  'ecd',
  'ef',
  'favorites_only',
  'fef',
  'ghprf',
  'if',
  'pf',
  'propf',
] as const;

/** Mailbox views the server knows; any other string is reported as `other`. */
const EMAIL_VIEWS = new Set([
  'all',
  'drafts',
  'important',
  'inbox',
  'other',
  'sent',
  'spam',
  'trash',
]);

function emailViewLabel(view: unknown): string {
  if (view === undefined) return 'none';
  return typeof view === 'string' && EMAIL_VIEWS.has(view) ? view : 'other';
}

/** A low-cardinality description of a Soup request, without filter values. */
export function soupQueryShape({
  params,
  body,
  groupBy,
}: SoupListRequest): string {
  const record = body as Record<string, unknown>;
  const targets = SHAPE_KEYS.filter((key) => record[key] !== undefined);
  return [
    `sort=${params.sort_method ?? 'default'}`,
    `group=${groupBy?.type ?? 'none'}`,
    `view=${emailViewLabel(record.emailView)}`,
    `targets=${targets.join(',') || 'none'}`,
  ].join(' ');
}

/**
 * A Soup list request GraphQL Soup cannot translate. Soup lists read only
 * GraphQL, so the list shows this as its error state. Its message and
 * attributes hold the translator's fixed reason and the request's shape,
 * never a filter value.
 */
export class UntranslatableSoupListError
  extends Error
  implements AttributedError
{
  override readonly name = 'UntranslatableSoupListError';
  readonly telemetryAttributes: {
    'soup.untranslatable.reason': string;
    'soup.untranslatable.shape': string;
    'soup.untranslatable.kind': 'flat' | 'grouped';
  };

  constructor(reason: string, shape: string, kind: 'flat' | 'grouped') {
    super(`GraphQL Soup cannot translate this list: ${reason}`);
    this.telemetryAttributes = {
      'soup.untranslatable.reason': reason,
      'soup.untranslatable.shape': shape,
      'soup.untranslatable.kind': kind,
    };
  }
}

/**
 * Why a request has no GraphQL translation, or undefined when it has one.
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
    const reason =
      error instanceof UnsupportedGraphqlSoupError
        ? error.reason
        : 'translator error';
    return new UntranslatableSoupListError(
      reason.slice(0, MAX_REASON_LENGTH),
      soupQueryShape(args),
      args.groupBy ? 'grouped' : 'flat'
    );
  }
}

const loggedShapes = new Set<string>();

/** Logs each distinct reason and shape once per session. */
export function reportUntranslatableSoupList(
  error: UntranslatableSoupListError
): void {
  const attributes = error.telemetryAttributes;
  const key = `${attributes['soup.untranslatable.reason']}|${attributes['soup.untranslatable.shape']}`;
  if (loggedShapes.has(key) || loggedShapes.size >= MAX_LOGGED_SHAPES) return;
  loggedShapes.add(key);
  Telemetry.error(error, { surface: 'soup-list' });
}

/** Test seam: forget which shapes were already logged this session. */
export function resetUntranslatableSoupListLog(): void {
  loggedShapes.clear();
}
