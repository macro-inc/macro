import { t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useUserId } from '@core/context/user';
import { Skeleton } from '@ui/components/Skeleton';
import { Show } from 'solid-js';
import { ProjectChip } from './components/project-chip';
import { openProject } from './open-project';
import { useProjectIdentityQuery } from './queries/project-identity';

/** Native project attachment adapter for channel messages and channel files. */
export function ProjectAttachment(props: { id: string }) {
  const layout = useSplitLayout();
  const userId = useUserId();
  const query = useProjectIdentityQuery(() => props.id, userId);
  return (
    <Show
      when={!query.isPending}
      fallback={<Skeleton.Chip label={t('tasksView.loadingProject')} />}
    >
      <ProjectChip
        reference={
          !query.isError && query.isSuccess && query.data
            ? {
                state: 'visible',
                id: query.data.id,
                name: query.data.name,
                appearance: query.data.appearance,
              }
            : { state: 'unavailable' }
        }
        onOpen={(id, event) =>
          openProject(layout, id, { newSplit: event.shiftKey })
        }
      />
    </Show>
  );
}
