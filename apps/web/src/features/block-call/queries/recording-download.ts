import type { DownloadSource } from '@core/util/createFileDownload';
import type { CallRecord } from '@service-call/client';
import { fetchPresignedBlobWithProgress } from '@service-storage/util/fetchPresigned';
import { fileExtension } from '@service-storage/util/filename';
import type { PlayablePart } from '../core/recording-parts';

/**
 * A call's recording, saved as `fileName` with the recording's own
 * extension, or undefined while the call has no recording. A recording that
 * was stopped and resumed saves the one `part` asked for.
 */
export function callRecordingDownloadSource(
  record: CallRecord,
  fileName: string,
  part?: PlayablePart
): DownloadSource | undefined {
  const url = part?.url ?? record.recordingUrl;
  if (!url) return undefined;
  return {
    // The presigned URL is re-signed on every refetch; the call is stable.
    id: part ? `${record.callId}:${part.index}` : record.callId,
    name: fileName,
    load: async ({ signal, onProgress }) => {
      const urlName = new URL(url, location.href).pathname.split('/').at(-1);
      const name = `${fileName}.${fileExtension(urlName) ?? 'mp4'}`;
      const result = await fetchPresignedBlobWithProgress(url, onProgress, {
        signal,
      });
      return result.map((blob) => ({ blob, name }));
    },
  };
}
