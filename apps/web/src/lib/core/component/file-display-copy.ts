import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';

/** What a file viewer shows, for its loading and display-failed messages. */
export type FileDisplayKind =
  | 'document'
  | 'task'
  | 'canvas'
  | 'code'
  | 'video'
  | 'image'
  | 'pdf'
  | 'file';

export function fileLoadingLabel(kind: FileDisplayKind): string {
  return match(kind)
    .with('document', () => t('drive.loadingDocument'))
    .with('task', () => t('drive.loadingTask'))
    .with('canvas', () => t('drive.loadingCanvas'))
    .with('code', () => t('drive.loadingCodeDocument'))
    .with('video', () => t('drive.loadingVideo'))
    .with('image', () => t('drive.loadingImage'))
    .with('pdf', () => t('drive.loadingPdf'))
    .with('file', () => t('drive.loadingFile'))
    .exhaustive();
}

export function fileDisplayFailedMessage(kind: FileDisplayKind): string {
  return match(kind)
    .with('document', () => t('drive.displayFailedDocument'))
    .with('task', () => t('drive.displayFailedTask'))
    .with('canvas', () => t('drive.displayFailedCanvas'))
    .with('code', () => t('drive.displayFailedCodeDocument'))
    .with('video', () => t('drive.displayFailedVideo'))
    .with('image', () => t('drive.displayFailedImage'))
    .with('pdf', () => t('drive.displayFailedPdf'))
    .with('file', () => t('drive.displayFailedFile'))
    .exhaustive();
}
