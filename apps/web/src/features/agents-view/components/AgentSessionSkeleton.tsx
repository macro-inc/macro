import { TranscriptSkeletonTurns } from '@app/features/block-agent/ui/TranscriptSkeleton';
import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { Topbar } from './Topbar';

/** A conversation until its first load resolves, laid out like its pane. */
export function AgentSessionSkeleton() {
  return (
    <>
      <Topbar
        titleContent={
          <Skeleton.Root label={t('common.loadingConversation')}>
            <Skeleton.Line size="sm" width={160} />
          </Skeleton.Root>
        }
      />
      <Skeleton.Root
        label={t('common.loadingConversation')}
        class="relative min-h-0 min-w-0 flex-1"
      >
        <div class="pane absolute inset-0 flex flex-col touch:pb-(--mobile-content-inset-bottom)">
          <div class="min-h-0 flex-1 overflow-hidden">
            <TranscriptSkeletonTurns />
          </div>
          <div class="flex w-full shrink-0 justify-center px-4 pb-2.5 touch:px-(--mobile-chrome-gutter) touch:pb-0">
            <div class="composer-anchor mx-auto flex w-full max-w-[896px] flex-col gap-2">
              <Skeleton.Box
                radius="xl"
                class="h-23 w-full rounded-[28px] touch:h-12.5 touch:rounded-[32px]"
              />
            </div>
          </div>
        </div>
      </Skeleton.Root>
    </>
  );
}
