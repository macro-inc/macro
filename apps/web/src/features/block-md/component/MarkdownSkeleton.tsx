import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui';
import { isMarkdownWide } from '../wide-mode';

/** A markdown document before its block loads. */
export function MarkdownSkeleton(props: { insideScroll?: boolean }) {
  return (
    <Skeleton.DocPage
      label={t('documentLoading.document')}
      wide={isMarkdownWide()}
      class={
        props.insideScroll ? undefined : 'touch:pt-(--mobile-content-inset-top)'
      }
    />
  );
}
