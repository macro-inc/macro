import type { SplitRoutesManifest } from '@app/lib/split-router';
import {
  leaveDeletedEntry,
  type PaneHistories,
  showsDocument,
} from '@components/app/split-layout/leave-deleted-entry';

export async function leaveDeletedMarkdownBlock(
  router: PaneHistories & { routes: SplitRoutesManifest },
  documentId: string,
  returnToList: () => unknown
) {
  const shows = showsDocument(router.routes, documentId);
  await returnToList();
  await leaveDeletedEntry(router, shows);
}
