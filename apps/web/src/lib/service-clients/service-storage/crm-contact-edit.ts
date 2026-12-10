import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { recordExternalWrite } from '@graphql-cache/exchange/external-writes';
import { UNKNOWN_CACHE_GENERATION } from '@graphql-cache/generation-mirror';
import { recordSessionCacheWrite } from '@graphql-cache/lifecycle';
import { captureCacheWriteSession } from '@graphql-cache/session-writes';
import { Telemetry } from '@macro-inc/observability';
import { stringifyDocument } from '@urql/core';
import type { CrmContactResponse } from './generated/schemas/crmContactResponse';
import {
  CrmContactCacheWriteDocument,
  type CrmContactCacheWriteSubscription,
  CrmContactRoleCacheWriteDocument,
  type CrmContactRoleCacheWriteSubscription,
} from './graphql/generated/graphql';
import { getGraphqlSoupCacheHost, getGraphqlSoupClient } from './graphql-soup';

/** Capture session identity before dispatching a contact edit over REST. */
export function prepareCrmContactEdit() {
  const canCache = captureQueryAuthorization();
  const session = captureCacheWriteSession();
  const client = getGraphqlSoupClient();
  const host = getGraphqlSoupCacheHost();
  const generation =
    host?.authority?.snapshot()?.generation ?? UNKNOWN_CACHE_GENERATION;
  const isCurrent = () =>
    canCache() &&
    session.isCurrent() &&
    client === getGraphqlSoupClient() &&
    host === getGraphqlSoupCacheHost();
  const write = (
    contactId: string,
    write: { query: string; operationName: string; data: unknown }
  ) =>
    session.run(async () => {
      if (!host || host.disabled || !isCurrent()) return;
      recordExternalWrite(host, ['GraphqlSoupCrmContact']);
      try {
        // A rejected bootstrap cannot have written this record. Prove storage
        // readiness before creating a cleanup obligation for the mutation.
        await host.currentRevision();
        if (host.disabled || !isCurrent()) return;
        recordSessionCacheWrite(host, `GraphqlSoupCrmContact:${contactId}`);
        await host.writeQuery({ generation, ...write });
      } catch (error) {
        Telemetry.error(error);
        // The server committed; cache repair must never turn that into a failed save.
        if (isCurrent()) {
          try {
            await host.deleteRecords(
              [`GraphqlSoupCrmContact:${contactId}`],
              generation
            );
          } catch (error) {
            Telemetry.error(error);
          }
        }
      }
    });
  return {
    isCurrent,
    async invalidate(contactId: string) {
      await session.run(async () => {
        if (!host || host.disabled || !isCurrent()) return;
        recordExternalWrite(host, ['GraphqlSoupCrmContact']);
        try {
          await host.deleteRecords(
            [`GraphqlSoupCrmContact:${contactId}`],
            generation
          );
        } catch (error) {
          Telemetry.error(error);
        }
      });
    },
    async commit(contact: CrmContactResponse, companyName: string | null) {
      await write(contact.id, {
        query: stringifyDocument(CrmContactCacheWriteDocument),
        operationName: 'CrmContactCacheWrite',
        data: {
          soupUpdates: [
            {
              __typename: 'SoupUpdated',
              item: {
                __typename: 'GraphqlSoupCrmContact',
                id: contact.id,
                parentCompanyId: contact.companyId ?? null,
                parentCompanyName: companyName,
                emailAddress: contact.email ?? null,
                updatedAt: contact.updatedAt,
              },
            },
          ],
        } satisfies CrmContactCacheWriteSubscription,
      });
    },
    async commitRole(contact: CrmContactResponse) {
      await write(contact.id, {
        query: stringifyDocument(CrmContactRoleCacheWriteDocument),
        operationName: 'CrmContactRoleCacheWrite',
        data: {
          soupUpdates: [
            {
              __typename: 'SoupUpdated',
              item: {
                __typename: 'GraphqlSoupCrmContact',
                id: contact.id,
                role: contact.role ?? null,
                updatedAt: contact.updatedAt,
              },
            },
          ],
        } satisfies CrmContactRoleCacheWriteSubscription,
      });
    },
  };
}
