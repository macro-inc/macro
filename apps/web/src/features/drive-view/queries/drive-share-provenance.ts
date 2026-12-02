import { NIL_UUID } from '@app/features/soup/filters';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { Telemetry } from '@macro-inc/observability';
import {
  chainTrees,
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import {
  DriveSoupShareProvenanceDocument,
  type DriveSoupShareProvenanceQuery,
  type GraphqlShareProvenanceKind,
  type SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupNetworkClient } from '@service-storage/graphql-soup';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
} from 'solid-js';
import {
  type DriveShareProvenance,
  type DriveShareProvenanceKind,
  driveShareProvenanceKey,
} from '../core/drive-share-provenance';

/** Rows per request; Soup caps a client page at 500. */
const BATCH = 200;

type ProvenanceType = 'document' | 'database' | 'form';

type Entry = { key: string; type: ProvenanceType; id: string };

const TYPENAMES: Partial<Record<string, ProvenanceType>> = {
  GraphqlSoupDocument: 'document',
  GraphqlSoupDatabase: 'database',
  GraphqlSoupForm: 'form',
};

function provenanceType(type: EntityData['type']): ProvenanceType | undefined {
  return type === 'document' || type === 'database' || type === 'form'
    ? type
    : undefined;
}

function provenanceKind(
  kind: GraphqlShareProvenanceKind
): DriveShareProvenanceKind {
  switch (kind) {
    case 'DIRECT':
      return 'direct';
    case 'DM':
      return 'dm';
    case 'CHANNEL':
      return 'channel';
    case 'TEAM':
      return 'team';
  }
}

/** A Soup page of exactly the named rows, every other kind pinned to nothing. */
export function driveShareProvenanceInput(
  entries: readonly Pick<Entry, 'type' | 'id'>[]
): SoupInitialInput {
  const ids = (type: ProvenanceType) =>
    entries.flatMap((entry) => (entry.type === type ? [entry.id] : []));
  const documents = ids('document');
  const databases = ids('database');
  const forms = ids('form');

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
    pf: literalTree({ projectId: NIL_UUID }),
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

export type DriveShareProvenanceSource = {
  byKey: Accessor<ReadonlyMap<string, DriveShareProvenance>>;
  get: (
    entity: Pick<EntityData, 'type' | 'id'>
  ) => DriveShareProvenance | undefined;
  isLoading: Accessor<boolean>;
};

/**
 * How each Shared with me row reached the viewer, read from Soup's
 * `shareProvenance` edge for the rows on screen. It asks only for rows it has
 * not read in this session, in batches, so loading another page reads only
 * that page's rows. A row the viewer was not shared (one they own) settles
 * with no entry.
 */
export function createDriveShareProvenanceSource(options: {
  enabled: Accessor<boolean>;
  entities: Accessor<readonly Pick<EntityData, 'type' | 'id'>[]>;
}): DriveShareProvenanceSource {
  const [byKey, setByKey] = createSignal<
    ReadonlyMap<string, DriveShareProvenance>
  >(new Map());
  const [pending, setPending] = createSignal(0);

  // Read or being read in the current enabled session.
  const seen = new Set<string>();
  let generation = 0;

  const wanted = createMemo<readonly Entry[]>(() => {
    if (!options.enabled()) return [];
    const entries = new Map<string, Entry>();
    for (const entity of options.entities()) {
      const type = provenanceType(entity.type);
      if (!type) continue;
      const key = driveShareProvenanceKey(type, entity.id);
      entries.set(key, { key, type, id: entity.id });
    }
    return [...entries.values()];
  });

  const forget = (batch: readonly Entry[]) => {
    // Read the batch again when the rows on screen next change.
    for (const entry of batch) seen.delete(entry.key);
  };

  const fetchBatch = (batch: readonly Entry[]) =>
    Telemetry.span('drive.share_provenance', async (span) => {
      span.setAttr('drive.share_provenance.rows', batch.length);
      const result = await getGraphqlSoupNetworkClient()
        .query<DriveSoupShareProvenanceQuery>(
          DriveSoupShareProvenanceDocument,
          { input: { initial: driveShareProvenanceInput(batch) } },
          { requestPolicy: 'network-only' }
        )
        .toPromise();
      if (result.error) span.error('Share provenance read failed');
      span.setAttr(
        'drive.share_provenance.returned',
        result.data?.user.soup.items.length ?? 0
      );
      return result;
    });

  const read = async (batch: readonly Entry[], current: number) => {
    try {
      const result = await fetchBatch(batch);
      if (current !== generation) return;
      if (!result.data) {
        forget(batch);
        return;
      }
      const found = result.data.user.soup.items.flatMap((item) => {
        const type = TYPENAMES[item.__typename];
        const provenance = item.shareProvenance;
        if (!type || !provenance) return [];
        return [
          {
            entityType: type,
            entityId: item.id,
            kind: provenanceKind(provenance.kind),
            channelId: provenance.channelId ?? null,
            channelName: provenance.channelName ?? null,
            teamId: provenance.teamId ?? null,
            teamName: provenance.teamName ?? null,
          } satisfies DriveShareProvenance,
        ];
      });
      if (found.length === 0) return;
      setByKey((previous) => {
        const next = new Map(previous);
        for (const entry of found)
          next.set(
            driveShareProvenanceKey(entry.entityType, entry.entityId),
            entry
          );
        return next;
      });
    } catch (error) {
      if (current === generation) forget(batch);
      throw error;
    } finally {
      if (current === generation) setPending((count) => Math.max(0, count - 1));
    }
  };

  createEffect(() => {
    if (!options.enabled()) {
      generation += 1;
      seen.clear();
      setPending(0);
      setByKey(new Map());
      return;
    }

    const missing = wanted().filter((entry) => !seen.has(entry.key));
    for (let start = 0; start < missing.length; start += BATCH) {
      const batch = missing.slice(start, start + BATCH);
      for (const entry of batch) seen.add(entry.key);
      setPending((count) => count + 1);
      fireAndForget(read(batch, generation), 'drive-share-provenance');
    }
  });

  onCleanup(() => {
    generation += 1;
  });

  return {
    byKey,
    get: (entity) =>
      byKey().get(driveShareProvenanceKey(entity.type, entity.id)),
    isLoading: () => pending() > 0,
  };
}
