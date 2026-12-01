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
