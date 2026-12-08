import { analytics } from '@app/lib/analytics';
import { catchToResult } from '@core/util/result';
import { queryAccountSession } from '@queries/auth/account-scope';
import { removeHistoryItem } from '@queries/history/history';
import { duplicateDatabase } from '@queries/storage/databases';
import { getDeletedTree } from '@queries/storage/deleted';
import {
  duplicateEntity,
  forgetMissingEntity,
  type OnSoupDeletion,
  permanentlyDeleteEntity,
  restoreEntity,
  trashEntity,
} from '@queries/storage/entity-mutations';
import { cognitionApiServiceClient } from '@service-cognition/client';
import { emailClient } from '@service-email/client';
import { type ItemType, storageServiceClient } from '@service-storage/client';
import type { FileType } from '@service-storage/generated/schemas/fileType';
import type { Item } from '@service-storage/generated/schemas/item';
import { refetchResources } from '@service-storage/util/refetchResources';

const DEFAULT_CHUNK_SIZE = 10;
const ENTITY_TYPES = {
  document: 'DOCUMENT',
  project: 'PROJECT',
  chat: 'CHAT',
} as const;

export async function getItemAccessLevel({
  itemType,
  id,
}: {
  itemType: ItemType;
  id: string;
}) {
  switch (itemType) {
    case 'project':
      const maybeProjectMetadata =
        await storageServiceClient.projects.getProject({
          id,
        });
      if (maybeProjectMetadata.isOk()) {
        return maybeProjectMetadata.value.userAccessLevel;
      }
      break;

    case 'document':
      const maybeDocumentMetadata =
        await storageServiceClient.getDocumentMetadata({
          documentId: id,
        });
      if (maybeDocumentMetadata.isOk()) {
        return maybeDocumentMetadata.value.userAccessLevel;
      }
      break;

    case 'chat':
      const maybeChatMetadata = await cognitionApiServiceClient.getChat({
        chat_id: id,
      });
      if (maybeChatMetadata.isOk()) {
        return maybeChatMetadata.value.userAccessLevel;
      }
      break;
    case 'email':
      const maybeThread = await emailClient.getThread({
        thread_id: id,
        limit: 1,
      });
      if (maybeThread.isOk()) {
        return maybeThread.value.thread.access_level;
      }
      break;
    default:
      return;
  }
}

/** Backend only supports code file changes */
export async function setFileType(args: {
  id: string;
  fileType: FileType;
}): Promise<boolean> {
  const { id, fileType } = args;

  const result = await storageServiceClient.editDocument({
    documentId: id,
    fileType: { set: fileType },
  });

  if (result.isErr()) {
    return false;
  }

  return true;
}

type DeleteAccess =
  | { kind: 'level'; level: string | undefined }
  | { kind: 'missing' }
  | { kind: 'unknown' };

const MISSING_DOCUMENT_CODES = new Set(['NOT_FOUND', 'GONE']);
const REFUSED_DOCUMENT_CODES = new Set(['FORBIDDEN', 'UNAUTHORIZED']);

/** A document's access as a delete needs it. A 404 or 410 means the server no
 * longer has it; a refusal means the caller is not its owner. Any other failed
 * read (offline, a server error) says nothing about ownership. Other kinds
 * keep `getItemAccessLevel`'s answer. */
async function deleteAccess(
  itemType: ItemType,
  id: string
): Promise<DeleteAccess> {
  if (itemType !== 'document')
    return {
      kind: 'level',
      level: await getItemAccessLevel({ itemType, id }),
    };
  const metadata = await storageServiceClient.getDocumentMetadata({
    documentId: id,
  });
  if (metadata.isOk())
    return { kind: 'level', level: metadata.value.userAccessLevel };
  const codes = metadata.error.map((error) => error.code);
  if (codes.some((code) => MISSING_DOCUMENT_CODES.has(code)))
    return { kind: 'missing' };
  if (codes.some((code) => REFUSED_DOCUMENT_CODES.has(code)))
    return { kind: 'level', level: undefined };
  return { kind: 'unknown' };
}

export async function deleteItem(
  args: { itemType: ItemType; id: string },
  onGraphqlDeletion?: OnSoupDeletion
): Promise<boolean> {
  const { itemType, id } = args;

  const session = queryAccountSession();
  const access = await deleteAccess(itemType, id);
  if (session !== queryAccountSession()) return false;
  if (access.kind === 'unknown') return false;
  if (access.kind === 'missing') {
    // Only a stale copy on this device is left: a history removal would
    // report success and leave it listed.
    const forgotten = await forgetMissingEntity(
      { type: 'DOCUMENT', id },
      onGraphqlDeletion
    );
    if (forgotten) refetchResources();
    return forgotten;
  }
  const accessLevel = access.level;

  if (accessLevel === 'owner') {
    if (
      itemType !== 'document' &&
      itemType !== 'project' &&
      itemType !== 'chat'
    )
      return false;
    const result = await catchToResult(() =>
      trashEntity({ type: ENTITY_TYPES[itemType], id }, onGraphqlDeletion)
    );
    if (result.isErr()) {
      return false;
    }
  } else {
    if (
      itemType === 'channel' ||
      itemType === 'email' ||
      itemType === 'channel_message' ||
      itemType === 'routine' ||
      itemType === 'call' ||
      itemType === 'foreign'
    )
      return false;

    const removed = await removeHistoryItem(itemType, id);
    if (!removed) return false;
  }

  analytics.track('delete_entity', {
    entityType: itemType,
    entityId: id,
    deleteType: 'soft',
  });

  refetchResources();
  return true;
}

export async function bulkDelete(
  selectedItems: Item[],
  chunkSize: number = DEFAULT_CHUNK_SIZE
): Promise<{ success: boolean; failedItems: Item[] }> {
  const failedItems: Item[] = [];

  for (let i = 0; i < selectedItems.length; i += chunkSize) {
    const chunk = selectedItems.slice(i, i + chunkSize);

    const results = await Promise.allSettled(
      chunk.map((item) =>
        deleteItem({
          itemType: item.type,
          id: item.id,
        })
      )
    );

    results.forEach((result, index) => {
      if (
        result.status === 'rejected' ||
        (result.status === 'fulfilled' && !result.value)
      ) {
        failedItems.push(chunk[index]);
      }
    });
  }

  return {
    success: failedItems.length === 0,
    failedItems,
  };
}

/** Whether an item type can be duplicated; folders copy with their contents. */
export function canDuplicateItemType(
  itemType: string
): itemType is 'document' | 'database' | 'project' {
  return (
    itemType === 'document' || itemType === 'database' || itemType === 'project'
  );
}

export async function copyItem(args: {
  itemType: ItemType;
  id: string;
  name: string;
}): Promise<string | null> {
  const { itemType, id, name } = args;
  const createCopyName = (originalName: string): string => {
    return `${originalName} copy`;
  };

  let newId = '';
  // Databases are not Soup items, so the GraphQL mutation could not name
  // the copy; their own route answers it.
  if (itemType === 'database') {
    const result = await duplicateDatabase({ id, name: createCopyName(name) });
    if (result.isErr()) return null;
    newId = result.value;
  } else if (itemType === 'document' || itemType === 'project') {
    const result = await catchToResult(() =>
      duplicateEntity(
        { type: ENTITY_TYPES[itemType], id },
        createCopyName(name)
      )
    );
    if (result.isErr()) return null;
    newId = result.value;
  } else {
    return null;
  }

  analytics.track('create_entity', {
    entityType: itemType,
    entityId: newId,
    via: 'duplicate',
    sourceEntityId: id,
  });

  refetchResources();
  return newId;
}

export async function revertDelete(args: {
  itemType: ItemType;
  id: string;
}): Promise<boolean> {
  const { itemType, id } = args;

  if (itemType !== 'document' && itemType !== 'project' && itemType !== 'chat')
    return false;

  const result = await catchToResult(() =>
    restoreEntity({ type: ENTITY_TYPES[itemType], id })
  );
  if (result.isErr()) {
    return false;
  }

  refetchResources();
  return true;
}

export async function permanentlyDelete(args: {
  itemType: ItemType;
  id: string;
}): Promise<boolean> {
  const { itemType, id } = args;
  if (itemType !== 'document' && itemType !== 'project' && itemType !== 'chat')
    return false;

  const result = await catchToResult(() =>
    permanentlyDeleteEntity({ type: ENTITY_TYPES[itemType], id })
  );
  if (result.isErr()) {
    return false;
  }

  analytics.track('delete_entity', {
    entityType: itemType,
    entityId: id,
    deleteType: 'permanent',
  });
  return true;
}

export async function bulkPermanentlyDelete(
  selectedItems: Item[],
  chunkSize: number = DEFAULT_CHUNK_SIZE
): Promise<{ success: boolean; failedItems: Item[] }> {
  const failedItems: Item[] = [];

  const selectedItemIds = new Set(selectedItems.map((item) => item.id));
  const deleteTree = getDeletedTree();

  const descendants: Item[] = [];

  const eldestItemsOnly = selectedItems.filter((item) => {
    const getParentId = (item: Item) => {
      return item.type === 'project' ? item.parentId : item.projectId;
    };

    let currentItem = item;
    while (currentItem) {
      const parentId = getParentId(currentItem);
      if (!parentId || !deleteTree.itemMap[parentId]?.item) break;

      if (selectedItemIds.has(parentId)) {
        descendants.push(item);
        return false;
      }

      currentItem = deleteTree.itemMap[parentId]?.item;
      if (!currentItem) break;
    }

    return true;
  });

  for (let i = 0; i < eldestItemsOnly.length; i += chunkSize) {
    const chunk = selectedItems.slice(i, i + chunkSize);

    const results = await Promise.allSettled(
      chunk.map((item) =>
        permanentlyDelete({
          itemType: item.type,
          id: item.id,
        })
      )
    );

    // Reverse of above, we need to push not only failed items, but also any of their descendants in selectedItems to failedItems
    results.forEach((result, index) => {
      if (
        result.status === 'rejected' ||
        (result.status === 'fulfilled' && !result.value)
      ) {
        const failedItem = chunk[index];
        failedItems.push(failedItem);

        const findChildren = (item: Item): Item[] => {
          const children: Item[] = [];
          const node = deleteTree.itemMap[item.id];
          if (!node) return children;

          node.children.forEach((child) => {
            if (selectedItemIds.has(child.id)) {
              children.push(child);
              children.push(...findChildren(child));
            }
          });

          return children;
        };

        failedItems.push(...findChildren(failedItem));
      }
    });
  }

  return {
    success: failedItems.length === 0,
    failedItems,
  };
}

export async function bulkRevertDelete(
  selectedItems: Item[],
  chunkSize: number = DEFAULT_CHUNK_SIZE
): Promise<{ success: boolean; failedItems: Item[] }> {
  const failedItems: Item[] = [];

  // Process items in chunks
  for (let i = 0; i < selectedItems.length; i += chunkSize) {
    const chunk = selectedItems.slice(i, i + chunkSize);

    const results = await Promise.allSettled(
      chunk.map((item) =>
        revertDelete({
          itemType: item.type,
          id: item.id,
        })
      )
    );

    // Process results for this chunk
    results.forEach((result, index) => {
      if (
        result.status === 'rejected' ||
        (result.status === 'fulfilled' && !result.value)
      ) {
        failedItems.push(chunk[index]);
      }
    });
  }

  return {
    success: failedItems.length === 0,
    failedItems,
  };
}
