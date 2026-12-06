import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';

/** A PDF before its pages paint: a stack of page sheets. */
export function PdfSkeleton(props: { class?: string }) {
  return (
    <Skeleton.DocPage
      label={t('documentLoading.pdf')}
      variant="pdf"
      class={props.class}
    />
  );
}
