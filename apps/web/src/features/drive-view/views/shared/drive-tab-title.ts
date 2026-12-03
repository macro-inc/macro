import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import type { DriveTab } from '../../core/types';

/** The header title of a Drive tab, shared by the desktop and touch views. */
export function driveTabTitle(tab: DriveTab): string {
  return match(tab)
    .with('owned', () => t('drive.myDrive'))
    .with('recent', () => t('drive.recent'))
    .with('shared', () => t('drive.sharedWithMe'))
    .with('starred', () => t('drive.starred'))
    .with('trash', () => t('drive.trash'))
    .exhaustive();
}
