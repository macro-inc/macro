import { ThrownResultError } from '@core/util/result';
import { staticFileClient } from './client';

export interface WaitForStaticFileUploadOptions {
  getMetadata?: typeof staticFileClient.getMetadata;
  sleep?: (ms: number) => Promise<void>;
  maxAttempts?: number;
}

/** Wait for static storage to acknowledge an image upload before attaching it. */
export async function waitForStaticFileUpload(
  fileId: string,
  options?: WaitForStaticFileUploadOptions
) {
  // Allow the static-file consumer's 20-second queue retry plus processing time.
  const getMetadata =
    options?.getMetadata ?? ((args) => staticFileClient.getMetadata(args));
  const sleep =
    options?.sleep ??
    ((ms: number) => new Promise((resolve) => setTimeout(resolve, ms)));
  const maxAttempts = options?.maxAttempts ?? 90;
  for (let attempt = 0; attempt < maxAttempts; attempt++) {
    const result = await getMetadata({ file_id: fileId });
    if (result.isOk()) {
      if (result.value.is_uploaded) return;
    } else {
      // Metadata reads are eventually consistent; a 404 right after upload can mean the row is not visible yet.
      const isNotFound =
        result.error.length > 0 &&
        result.error.every((error) => error.code === 'NOT_FOUND');
      if (!isNotFound) {
        throw new ThrownResultError(result.error);
      }
    }
    if (attempt < maxAttempts - 1) {
      await sleep(500);
    }
  }
  throw new Error('Picture upload confirmation timed out');
}
