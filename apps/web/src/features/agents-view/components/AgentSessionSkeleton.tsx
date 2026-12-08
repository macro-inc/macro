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
        <div class="pane absolute inset-0 flex flex-col">
          <div class="min-h-0 flex-1 overflow-hidden">
            <TranscriptSkeletonTurns />
          </div>
          <div class="dock">
            <div class="composer-anchor">
              <Skeleton.Box radius="xl" class="h-12 w-full" />
            </div>
          </div>
        </div>
      </Skeleton.Root>
    </>
  );
}
