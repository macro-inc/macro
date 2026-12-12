import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import { match } from 'ts-pattern';
import type { AgentsPage } from '../core/pages';

/** The new-conversation page: greeting over the composer, in its own layout. */
export function NewChatSkeleton() {
  return (
    <Skeleton.Root label={t('agentsView.loadingComposer')} class="contents">
      <section class="page newchat" data-active>
        <div class="col">
          <div class="greeting">
            <Skeleton.Line size="title" width="1/2" class="mx-auto" />
          </div>
          <Skeleton.Box radius="xl" class="h-28 w-full" />
        </div>
      </section>
    </Skeleton.Root>
  );
}

/** A page of the Agents workspace while its code or data loads. */
export function AgentsPageSkeleton(props: { page: AgentsPage }) {
  return match(props.page)
    .with('new', () => <NewChatSkeleton />)
    .with('routines', () => (
      <Skeleton.Table
        label={t('agentsView.loadingRoutines')}
        rows={6}
        class="p-6"
      />
    ))
    .with('agents', 'connections', 'archived', (page) => (
      <Skeleton.List
        label={
          page === 'connections' ? 'Loading connections' : 'Loading agents'
        }
        variant="entity"
        count={6}
        class="mx-auto w-full max-w-3xl p-6"
      />
    ))
    .exhaustive();
}
