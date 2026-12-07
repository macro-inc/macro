import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';

/** A markdown document before its block loads: title, pills, paragraphs. */
export function MarkdownSkeleton() {
  return <Skeleton.DocPage label={t('documentLoading.document')} />;
}
