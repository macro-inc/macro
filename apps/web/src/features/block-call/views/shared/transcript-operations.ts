import { t } from '@app/lib/i18n';
import type { CustomFileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import { fireAndForget } from '@core/util/fireAndForget';
import CopyIcon from '@icon/system/regular/copy.svg';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import type { TranscriptExport } from '../../primitives/transcript-export';

/** The call menu's Copy transcript and Download transcript items. */
export function transcriptFileOperations(
  transcript: TranscriptExport
): CustomFileOperation[] {
  if (!transcript.available()) return [];
  return [
    {
      group: 'file',
      get label() {
        return t('calls.copyTranscript');
      },
      icon: CopyIcon,
      copy: true,
      action: transcript.copy,
    },
    {
      group: 'file',
      get label() {
        return t('calls.downloadTranscript');
      },
      icon: DownloadIcon,
      action: () =>
        fireAndForget(transcript.download(), 'call-transcript-download'),
    },
  ];
}
