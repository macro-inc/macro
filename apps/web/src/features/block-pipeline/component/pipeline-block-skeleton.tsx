import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/** The pipeline block while its code loads: a header over its records. */
export function PipelineBlockSkeleton() {
  return <Skeleton.Pane label={t('common.loading')} />;
}
