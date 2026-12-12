import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { fireAndForget } from '@core/util/fireAndForget';
import { recordExternalWrite } from '@graphql-cache/exchange/external-writes';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { buildGraphqlEntitySoupInput } from '@queries/soup/graphql/entity-input';
import { stringifyDocument } from '@urql/core';
import {
  CrmRecordPipelineEntriesDocument,
  CrmVisibilityCacheWriteDocument,
  type CrmVisibilityCacheWriteSubscription,
  EntityPropertiesDocument,
} from './graphql/generated/graphql';
import { getGraphqlSoupCacheHost, getGraphqlSoupClient } from './graphql-soup';

/** Capture the session before REST dispatch; a late response cannot enter a new session. */
export function prepareCrmVisibilityWrite() {
  const canCache = captureQueryAuthorization();
  const client = getGraphqlSoupClient();
  const host = getGraphqlSoupCacheHost();
  const generation = cacheSessionGeneration.capture();
  const isCurrent = () =>
    canCache() &&
    client === getGraphqlSoupClient() &&
    host === getGraphqlSoupCacheHost();
  return {
    isCurrent,
    /** The record panels are separate readers from the active Soup list registry. */
    async refreshCompanyDeals(companyId: string, trace?: TraceContext) {
      if (!isCurrent()) return;
      const input = buildGraphqlEntitySoupInput('COMPANY', companyId);
      if (!input) return;
      const context = {
        requestPolicy: 'network-only' as const,
        allowOfflineFallback: false,
        externalCacheWriteTypes: ['GraphqlSoupCrmCompany'],
        [TRACE_PARENT_CONTEXT_KEY]: trace,
      };
      const read = () =>
        Promise.all([
          client
            .query(
              EntityPropertiesDocument,
              {
                input: { entityType: 'CRM_COMPANY', entityId: companyId },
              },
              context
            )
            .toPromise(),
          client
            .query(CrmRecordPipelineEntriesDocument, { input }, context)
            .toPromise(),
        ]);
      // urql can join a pre-write request even with network-only. Drain it,
      // then send again after settlement, without tearing down mounted readers.
      await read();
      if (!isCurrent()) return;
      const results = await read();
      for (const result of results) {
        if (result.error) throw result.error;
        if (!result.data)
          throw new Error('Restored company query returned no data');
      }
    },
    async commit(change: {
      companyId?: string;
      contactIds: string[];
      hidden: boolean;
    }) {
      if (!isCurrent() || !host) return;
      recordExternalWrite(
        host,
        change.companyId
          ? ['GraphqlSoupCrmCompany', 'GraphqlSoupCrmContact']
          : ['GraphqlSoupCrmContact']
      );
      const items: CrmVisibilityCacheWriteSubscription['soupUpdates'] =
        change.contactIds.map((id) => ({
          __typename: 'SoupUpdated',
          item: {
            __typename: 'GraphqlSoupCrmContact',
            id,
            hidden: change.hidden,
          },
        }));
      if (change.companyId)
        items.push({
          __typename: 'SoupUpdated',
          item: {
            __typename: 'GraphqlSoupCrmCompany',
            id: change.companyId,
            hidden: change.hidden,
          },
        });
      const keys = items.flatMap((item) =>
        item.__typename === 'SoupUpdated' && 'id' in item.item
          ? [`${item.item.__typename}:${item.item.id}`]
          : []
      );
      // The change was made through REST: a sync run in progress must not
      // write back or delete what it read before it.
      if (host.sync)
        fireAndForget(host.sync.fence(keys), 'crm-visibility-sync-fence');
      try {
        await host.writeQuery({
          generation,
          query: stringifyDocument(CrmVisibilityCacheWriteDocument),
          operationName: 'CrmVisibilityCacheWrite',
          data: {
            soupUpdates: items,
          } satisfies CrmVisibilityCacheWriteSubscription,
        });
      } catch (error) {
        Telemetry.error(error);
        // Confirmed writes stay successful even if the local cache is unavailable.
        if (isCurrent()) {
          try {
            await host.deleteRecords(keys, generation);
          } catch (error) {
            Telemetry.error(error);
          }
        }
      }
    },
  };
}
