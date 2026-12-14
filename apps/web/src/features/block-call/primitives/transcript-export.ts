import { t } from '@app/lib/i18n';
import { guestDisplayName } from '@channel/Call/call-identity';
import { toast } from '@core/component/Toast/Toast';
import { getDisplayName, tryMacroId } from '@core/user';
import { downloadFile } from '@filesystem/download';
import type { CallRecord } from '@service-call/client';
import type { Accessor } from 'solid-js';
import { playableParts } from '../core/recording-parts';
import { formatCallTranscript } from '../core/transcript-text';

type TranscriptRecord = Pick<
  CallRecord,
  | 'transcript'
  | 'guests'
  | 'recordingParts'
  | 'recordingUrl'
  | 'recordingStartedAt'
  | 'startedAt'
>;

export type TranscriptExport = ReturnType<typeof createTranscriptExport>;

/**
 * The call's Copy transcript and Download transcript: the spoken
 * transcript as plain text, timed as the transcript view shows it.
 */
export function createTranscriptExport(
  record: Accessor<TranscriptRecord>,
  callName: Accessor<string>
) {
  const available = () =>
    record().transcript.some((segment) => segment.content.trim() !== '');

  const text = () => {
    const current = record();
    const anchor = Date.parse(current.recordingStartedAt ?? current.startedAt);
    const timelineStartMs =
      playableParts(current)[0]?.anchorMs ??
      (Number.isFinite(anchor) ? anchor : null);
    return formatCallTranscript({
      title: callName(),
      segments: current.transcript,
      timelineStartMs,
      speakerName: (id) =>
        guestDisplayName(current, id) ||
        getDisplayName(tryMacroId(id)) ||
        t('calls.detailGuest'),
    });
  };

  /** Copies the transcript; `false` (after a failure toast) when it can't. */
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text());
      return true;
    } catch (error) {
      console.error('Failed to copy call transcript', error);
      toast.failure(t('calls.copyTranscriptFailed'));
      return false;
    }
  };

  const download = () =>
    downloadFile(
      new Blob([text()], { type: 'text/plain;charset=utf-8' }),
      `${callName()} ${t('calls.detailTranscript')}.txt`
    );

  return { available, copy, download };
}
