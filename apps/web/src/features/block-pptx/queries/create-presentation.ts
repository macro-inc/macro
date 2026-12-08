/**
 * Creating a new, blank PowerPoint presentation. The storage service makes
 * a 16:9 deck in the Office theme and stores it as a normal `.pptx`, so it
 * opens like any uploaded presentation.
 */

import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { invalidateUserQuota } from '@queries/auth';
import { postNewHistoryItem } from '@queries/history/history';
import { setPreviewOnCreate } from '@queries/preview/preview';
import { refetchSoupEntity } from '@queries/soup/cache';
import { storageServiceClient } from '@service-storage/client';

export async function createPresentationDocument(args: {
  title: string;
  projectId?: string;
  /** UI surface the creation originated from, for analytics. */
  source?: string;
}): Promise<string | undefined> {
  const generation = cacheSessionGeneration.capture();
  const created = await storageServiceClient.createPresentation({
    documentName: args.title,
    projectId: args.projectId,
  });
  fireAndForget(invalidateUserQuota(), 'create-presentation-document');
  if (created.isErr()) return undefined;
  const { documentId } = created.value;
  fireAndForget(
    postNewHistoryItem('document', documentId),
    'create-presentation-document'
  );
  setPreviewOnCreate({
    generation,
    itemId: documentId,
    itemType: 'document',
    name: args.title,
    fileType: 'pptx',
  });
  refetchSoupEntity(documentId, 'document', {
    ownTouch: true,
    refreshGraphql: true,
  });
  analytics.track('create_entity', {
    entityType: 'pptx',
    entityId: documentId,
    projectId: args.projectId,
    source: args.source,
  });
  return documentId;
}
