import { t } from '@app/lib/i18n';
import { createFileDownload } from '@core/util/createFileDownload';
import type { CallRecord } from '@service-call/client';
import type { Accessor } from 'solid-js';
import { partToDownload } from '../core/recording-parts';
import { callRecordingDownloadSource } from '../queries/recording-download';

/**
 * The recording's Download: the whole recording, or, for one its owner
 * stopped and resumed, the part at `partPosition` (the one playing), named
 * as its tab is.
 */
export function createRecordingDownload(
  record: Accessor<CallRecord>,
  callName: Accessor<string>,
  partPosition: Accessor<number>
) {
  const part = () => partToDownload(record(), partPosition());
  const download = createFileDownload(() => {
    const chosen = part();
    if (!chosen) return callRecordingDownloadSource(record(), callName());
    const partName = t('calls.detailRecordingPart', { number: chosen.number });
    return callRecordingDownloadSource(
      record(),
      `${callName()} ${partName}`,
      chosen.part
    );
  });
  const label = () => {
    const chosen = part();
    if (!chosen) return t('entityActions.download');
    return t('calls.downloadRecordingPart', { number: chosen.number });
  };
  const available = () =>
    part() !== undefined || Boolean(record().recordingUrl);
  return { start: download.start, label, available };
}
