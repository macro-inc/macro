import { NIL_UUID } from '@app/features/soup/filters';
import type { Span } from '@macro-inc/observability';
import {
  chainTrees,
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import {
  DriveSoupShareProvenanceDocument,
  type DriveSoupShareProvenanceQuery,
  type DriveSoupShareProvenanceQueryVariables,
  type GraphqlShareProvenanceKind,
  type SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { OperationResult } from '@urql/core';
import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { match } from 'ts-pattern';
import {
  CurrentDriveSpan,
  DriveShareProvenanceReader,
  type DriveShareProvenanceRow,
} from '../context/drive-services';
import { DriveReadError } from '../core/drive-errors';
import type {
  DriveShareProvenance,
  DriveShareProvenanceKind,
} from '../core/drive-share-provenance';

type ProvenanceType = DriveShareProvenanceRow['type'];

const TYPENAMES: Partial<Record<string, ProvenanceType>> = {
  GraphqlSoupDocument: 'document',
  GraphqlSoupDatabase: 'database',
  GraphqlSoupForm: 'form',
  GraphqlSoupProject: 'project',
};

/** A kind this build doesn't know yet labels nothing. */
function provenanceKind(
  kind: GraphqlShareProvenanceKind
): DriveShareProvenanceKind | undefined {
  return match(kind)
    .with('DIRECT', () => 'direct' as const)
    .with('DM', () => 'dm' as const)
    .with('CHANNEL', () => 'channel' as const)
    .with('TEAM', () => 'team' as const)
    .exhaustive(() => undefined);
}

/** A Soup page of exactly the named rows, every other kind pinned to nothing. */
export function driveShareProvenanceInput(
  entries: readonly Pick<DriveShareProvenanceRow, 'type' | 'id'>[]
): SoupInitialInput {
  const ids = (type: ProvenanceType) =>
    entries.flatMap((entry) => (entry.type === type ? [entry.id] : []));
  const documents = ids('document');
  const databases = ids('database');
  const forms = ids('form');
  const projects = ids('project');

  const trees: GraphqlTargetTrees = {
    asf: literalTree({ id: NIL_UUID }),
    calf: literalTree({ id: NIL_UUID }),
    callf: literalTree({ callId: NIL_UUID }),
    ccf: literalTree({ id: NIL_UUID }),
    cf: literalTree({ chatId: NIL_UUID }),
    chanf: literalTree({ channelId: NIL_UUID }),
    cthf: literalTree({ channelId: NIL_UUID }),
    ef: literalTree({ threadId: NIL_UUID }),
    fef: literalTree({ id: NIL_UUID }),
    pf:
      projects.length > 0
        ? chainTrees(
            'or',
            projects.map((id) => literalTree({ projectIdSelf: id }))
          )
        : literalTree({ projectId: NIL_UUID }),
    df: chainTrees(
      'or',
      (documents.length > 0 ? documents : [NIL_UUID]).map((id) =>
        literalTree({ id })
      )
    ),
  };
  if (databases.length > 0)
    trees.dbf = chainTrees(
      'or',
      databases.map((id) => literalTree({ id }))
    );
  if (forms.length > 0)
    trees.formf = chainTrees(
      'or',
      forms.map((id) => literalTree({ id }))
    );

  return {
    limit: entries.length,
    expand: true,
    sortMethod: 'UPDATED_AT',
    sortDirection: 'DESC',
    filters: graphqlTargetFilters(trees),
  };
}

/** The provenance edges a Soup page carries. */
export function driveShareProvenanceFound(
  data: DriveSoupShareProvenanceQuery | undefined
): DriveShareProvenance[] {
  return (data?.user.soup.items ?? []).flatMap((item) => {
    const type = TYPENAMES[item.__typename];
    const provenance = item.shareProvenance;
    const kind = provenance && provenanceKind(provenance.kind);
    if (!type || !provenance || !kind) return [];
    return [
      {
        entityType: type,
        entityId: item.id,
        kind,
        channelId: provenance.channelId ?? null,
        channelName: provenance.channelName ?? null,
        teamId: provenance.teamId ?? null,
        teamName: provenance.teamName ?? null,
      },
    ];
  });
}

/** What the reader reads of one urql result. */
type ProvenanceResult = Pick<
  OperationResult<DriveSoupShareProvenanceQuery>,
  'data' | 'error' | 'stale' | 'hasNext'
>;

/** A urql query: its request runs while something is subscribed. */
type ProvenanceSource = {
  subscribe: (onResult: (result: ProvenanceResult) => void) => {
    unsubscribe: () => void;
  };
};

/** The one query of Soup's GraphQL client the reader sends. */
export type DriveShareProvenanceClient = {
  query: (
    document: typeof DriveSoupShareProvenanceDocument,
    variables: DriveSoupShareProvenanceQueryVariables,
    context: { requestPolicy: 'network-only' }
  ) => ProvenanceSource;
};

/**
 * The query's first settled result. It stops listening once answered, and
 * interrupting the read unsubscribes, which cancels the request.
 */
const firstResult = (source: ProvenanceSource, span: Span | undefined) =>
  Effect.callback<ProvenanceResult>((resume) => {
    let answered = false;
    let subscription: { unsubscribe: () => void } | undefined;
    const listen = () =>
      source.subscribe((result) => {
        if (answered || result.stale || result.hasNext) return;
        answered = true;
        subscription?.unsubscribe();
        resume(Effect.succeed(result));
      });
    subscription = span ? span.run(listen) : listen();
    // An answer that came while subscribing had nothing to unsubscribe yet.
    if (answered) subscription.unsubscribe();
    return Effect.sync(() => subscription?.unsubscribe());
  });

/**
 * The provenance reader over Soup's GraphQL client, which the feature root
 * supplies. Every read goes to the network, under the read's span: the
 * labels must follow shares made since the page loaded.
 */
export function graphqlDriveShareProvenanceReader(
  client: () => DriveShareProvenanceClient
) {
  return Layer.succeed(DriveShareProvenanceReader, {
    read: (rows) =>
      Effect.flatMap(CurrentDriveSpan, (span) =>
        Effect.try({
          try: () =>
            client().query(
              DriveSoupShareProvenanceDocument,
              { input: { initial: driveShareProvenanceInput(rows) } },
              { requestPolicy: 'network-only' }
            ),
          catch: (cause) =>
            new DriveReadError({ read: 'share_provenance', cause }),
        }).pipe(Effect.flatMap((source) => firstResult(source, span)))
      ).pipe(
        Effect.map((result) => ({
          found: driveShareProvenanceFound(result.data),
          whole: !result.error,
          returned: result.data?.user.soup.items.length ?? 0,
        }))
      ),
  });
}
