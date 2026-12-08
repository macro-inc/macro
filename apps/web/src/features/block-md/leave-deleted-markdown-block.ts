import type { SplitRoutesManifest } from '@app/lib/split-router';
import {
  leaveDeletedEntry,
  type PaneHistories,
  showsDocument,
} from '@components/app/split-layout/leave-deleted-entry';

export async function leaveDeletedMarkdownBlock(
  router: PaneHistories & { routes: SplitRoutesManifest },
  documentId: string,
  returnToList: (options: { replace: true }) => unknown
) {
  const shows = showsDocument(router.routes, documentId);
  await returnToList({ replace: true });
  await leaveDeletedEntry(router, shows);
}
