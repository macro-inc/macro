import { isResponseFreeNetworkError } from '@core/util/request-error';
import { ThrownResultError, thrownResultErrorHasCode } from '@core/util/result';
import { sleep } from '@core/util/sleep';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { downloadExportedDocument } from '@service-storage/util/downloadExportedDocument';
import { syncServiceClient } from '@service-sync/client';
import { createSyncServiceSource } from '@service-sync/source';
import type { DocumentSyncAuthorization } from '@service-sync/source/authorization';
import { buildSeedSnapshot } from '../core/docx-seed';
import { isWordPackage } from '../core/word-package';
import {
  DOCX_NETWORK_RETRIES,
  DOCX_RETRY_DELAY_MS,
  docxOriginalQueryOptions,
} from './docx-original';
import type { DocxConnection } from './docx-session';

/**
 * The DOCX as uploaded, rebuilt by document storage from its stored parts.
 * Cached so views opening the same file share one download.
 */
export function fetchOriginalDocx(documentId: string): Promise<Uint8Array> {
  return Telemetry.span('docx.original.wait', async (span) => {
    span.setAttr('document.id', documentId);
    let attempts = 0;
    let dropped = 0;
    try {
      const original = await queryClient.fetchQuery(
        docxOriginalQueryOptions(documentId, async () => {
          attempts++;
          try {
            return await span.run(() =>
              downloadExportedDocument({ documentId })
            );
          } catch (error) {
            if (isResponseFreeNetworkError(error)) dropped++;
            throw error;
          }
        })
      );
      span.setAttr('docx.export.outcome', 'ready');
      span.setAttr('docx.original.word_package', isWordPackage(original));
      return original;
    } catch (error) {
      span.setAttr(
        'docx.export.outcome',
        thrownResultErrorHasCode(error, 'CONFLICT')
          ? 'processing_timeout'
          : 'failed'
      );
      span.error(error);
      throw error;
    } finally {
      span.setAttr('docx.export.retry_count', Math.max(0, attempts - 1));
      span.setAttr('docx.export.dropped_count', dropped);
    }
  });
}

export function docxSyncExists(documentId: string): Promise<boolean> {
  return Telemetry.span('docx.sync.exists', async (span) => {
    span.setAttr('document.id', documentId);
    let retries = 0;
    try {
      for (;;) {
        const result = await syncServiceClient.exists({ documentId });
        if (result.isOk()) return result.value.exists;
        const cause = new ThrownResultError(result.error);
        if (
          !isResponseFreeNetworkError(cause) ||
          retries >= DOCX_NETWORK_RETRIES
        )
          throw new Error('Unable to reach the sync service.', { cause });
        retries++;
        await sleep(DOCX_RETRY_DELAY_MS);
      }
    } catch (error) {
      span.error(error);
      throw error;
    } finally {
      span.setAttr('docx.sync.retry_count', retries);
    }
  });
}

export async function initializeDocxSync(
  documentId: string,
  snapshot: Uint8Array
): Promise<void> {
  const result = await syncServiceClient.initializeFromSnapshot({
    documentId,
    snapshot,
  });
  if (result.isErr()) throw new Error('Unable to initialize collaboration.');
}

export function buildDocxSeed(original: Uint8Array): Promise<Uint8Array> {
  return buildSeedSnapshot(original);
}

export function connectDocxSync(
  documentId: string,
  token: string | undefined,
  authorization?: DocumentSyncAuthorization
): DocxConnection {
  return createSyncServiceSource(documentId, token, authorization);
}
