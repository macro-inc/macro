import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';

/*
 * A block's skeleton while its code chunk loads (`BlockDefinition.loading`),
 * shaped like the block. Blocks replace these with layout-accurate ones.
 */

export function BlockPaneSkeleton() {
  return <Skeleton.Pane label={t('common.loading')} />;
}

export function BlockDocPageSkeleton() {
  return <Skeleton.DocPage label={t('common.loading')} />;
}

export function BlockPagedSkeleton() {
  return <Skeleton.DocPage label={t('common.loading')} variant="paged" />;
}

export function BlockPdfSkeleton() {
  return <Skeleton.DocPage label={t('common.loading')} variant="pdf" />;
}

export function BlockMessagesSkeleton() {
  return (
    <Skeleton.List label={t('common.loading')} variant="message" count={4} />
  );
}

export function BlockTableSkeleton() {
  return <Skeleton.Table label={t('common.loading')} />;
}

export function BlockSheetSkeleton() {
  return (
    <Skeleton.Table
      label={t('common.loading')}
      variant="sheet"
      rows={30}
      columns={12}
      class="size-full"
    />
  );
}

export function BlockMediaSkeleton() {
  return (
    <Skeleton.Media label={t('common.loading')} class="mx-auto max-w-3xl p-6" />
  );
}

export function BlockEditorSkeleton() {
  return (
    <Skeleton.EditorFrame
      label={t('common.loading')}
      canvas={<Skeleton.Box aspect="4/3" class="w-[min(80%,960px)]" />}
    />
  );
}

export function BlockCalendarSkeleton() {
  return <Skeleton.CalendarGrid label={t('common.loading')} />;
}
