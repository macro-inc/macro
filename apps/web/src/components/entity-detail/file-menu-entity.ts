import { useQuickAccess } from '@core/context/quickAccess';
import type { EntityData } from '@entity';

/**
 * The entity an open file's menu and commands act on: Quick Access's copy
 * when it has the file, since moves made elsewhere update it, else the one
 * built from the file's metadata, which still knows the file's folder on a
 * cold cache.
 */
export function useFileMenuEntity(
  fromMetadata: () => EntityData | undefined
): () => EntityData | undefined {
  const quickAccess = useQuickAccess();
  return () => {
    const metadata = fromMetadata();
    if (!metadata) return undefined;
    const item = quickAccess.getById(metadata.id);
    return item?.kind === 'entity' ? item.data : metadata;
  };
}
