import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { propertiesServiceClient } from '@service-properties/client';
import {
  acknowledgeGraphqlRestWrite,
  getGraphqlCacheHost,
} from '@service-storage/graphql-soup';
import { refreshPropertyCatalog } from './catalog/writes';

export type StatusCatalogTarget = { teamId: string | null };

export type StatusCatalogWrites = {
  created: { id: string; name: string; group: string; color: string | null }[];
  updated: { id: string; name?: string; color?: string | null }[];
  archived: string[];
  order: string[] | null;
};

/**
 * Apply one card's changes in order: edits, creates, archives, then the
 * order. Renames go first so a new status can take a name another one gave
 * up; creates go before archives so a category is never left empty. Two
 * statuses swapping names still conflict. Each write is idempotent (a create carries its own id), so Save
 * after a partial failure replays safely. The catalog reloads either way.
 */
export async function saveStatusCatalog(
  target: StatusCatalogTarget,
  writes: StatusCatalogWrites
): Promise<void> {
  const teamId = target.teamId ?? undefined;
  try {
    await Telemetry.span('tasks.statuses.save', async (span) => {
      span.setAttr('statuses.scope', teamId ? 'team' : 'personal');
      if (teamId) span.setAttr('team.id', teamId);
      span.setAttr('statuses.created', writes.created.length);
      span.setAttr('statuses.updated', writes.updated.length);
      span.setAttr('statuses.archived', writes.archived.length);
      span.setAttr('statuses.reordered', writes.order !== null);
      for (const { id, name, color } of writes.updated)
        await throwOnErr(() =>
          propertiesServiceClient.updateStatusOption(id, {
            // Names the catalog when `id` is a built-in it has not copied.
            team_id: teamId,
            name,
            // An empty color puts back the category's.
            color: color === undefined ? undefined : (color ?? ''),
          })
        );
      for (const status of writes.created)
        await throwOnErr(() =>
          propertiesServiceClient.createStatusOption({
            id: status.id,
            team_id: teamId,
            name: status.name,
            group: status.group,
            color: status.color ?? undefined,
          })
        );
      for (const id of writes.archived)
        await throwOnErr(() =>
          propertiesServiceClient.archiveStatusOption(id, teamId)
        );
      const order = writes.order;
      if (order)
        await throwOnErr(() =>
          propertiesServiceClient.reorderStatusOptions({
            team_id: teamId,
            option_ids: order,
          })
        );
    });
  } finally {
    const host = getGraphqlCacheHost();
    if (host) acknowledgeGraphqlRestWrite(host);
    await refreshPropertyCatalog().catch(() => undefined);
  }
}
