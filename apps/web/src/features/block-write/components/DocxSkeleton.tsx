import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';

/** A Word document before it opens: a page sheet in the reading column. */
export function DocxSkeleton() {
  return (
    <Skeleton.DocPage label={t('documentLoading.document')} variant="paged" />
  );
}
