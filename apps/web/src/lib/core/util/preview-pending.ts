import type { DocumentContent } from '@service-storage/generated/schemas/documentContent';
import type { DocumentContentFailure } from '@service-storage/generated/schemas/documentContentFailure';
import { thrownResultErrorHasCode } from './result';

/**
 * A file's content is still being prepared when the viewer's wait for it
 * ends, such as a Word document whose PDF preview has not been converted yet.
 */
export const PREVIEW_PENDING = 'PREVIEW_PENDING';

/** Whether a viewer's load failed because its file is still being prepared. */
export function isPreviewPending(error: unknown) {
  return thrownResultErrorHasCode(error, PREVIEW_PENDING);
}

/**
 * A file's content can't be prepared from what was stored, such as a
 * password-protected Word document: no wait or retry will show it.
 */
export const PREVIEW_FAILED = 'PREVIEW_FAILED';

/** Whether a viewer's load failed because its file can't be previewed. */
export function isPreviewFailed(error: unknown) {
  return thrownResultErrorHasCode(error, PREVIEW_FAILED);
}

/**
 * Why a file's content can't be prepared, when the service says it can't. A
 * service that names no reason predates failed content, so its answer is
 * treated as still pending.
 */
export function failedContentReason(
  content: DocumentContent
): DocumentContentFailure | undefined {
  if (content.state !== 'failed') return undefined;
  return content.failure ?? undefined;
}
