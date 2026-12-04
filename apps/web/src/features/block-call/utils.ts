import { t } from '@app/lib/i18n';
import { getDisplayNameParts } from '@core/user';
import { tryMacroId } from '@core/user/macroId';
import type { CallRecord } from '@service-call/client';

export function formatCallDuration(ms: number): string {
  const totalSeconds = Math.floor(ms / 1000);
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;
  if (hours > 0) return `${hours}h ${minutes}m`;
  if (minutes > 0) return `${minutes}m ${seconds}s`;
  return `${seconds}s`;
}

/**
 * Why a saved call's transcript is empty: it was never recorded, or its
 * owner deleted the recording and its transcript mid-call.
 */
export function transcriptEmptyText(record: CallRecord) {
  if (!record.recordingEnabled) return t('calls.detailNotRecorded');
  const deletedBy = record.recordingDiscardedBy;
  if (!deletedBy) return undefined;
  const name = getDisplayNameParts(tryMacroId(deletedBy));
  if (!name.firstName && !name.lastName)
    return t('calls.detailRecordingDeletedNote');
  return t('calls.detailRecordingDeletedBy', { name: name.fullName });
}
