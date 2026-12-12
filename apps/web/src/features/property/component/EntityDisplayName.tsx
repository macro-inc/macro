import { t } from '@app/lib/i18n';
import { Skeleton, type SkeletonLineSize } from '@ui/components/Skeleton';
import { cn } from '@ui/utils/classname';
import { Show } from 'solid-js';

/**
 * An entity's name from `usePropertyEntityDisplay`, or a line where it will
 * be while the entity's read loads and there is no name to show yet.
 */
export function EntityDisplayName(props: {
  name: string;
  loading: boolean;
  size?: SkeletonLineSize;
  class?: string;
}) {
  return (
    <Show
      when={props.loading && !props.name}
      fallback={<span class={cn('truncate', props.class)}>{props.name}</span>}
    >
      <Skeleton.Root
        label={t('taskProperties.loadingName')}
        class="inline-flex min-w-0"
      >
        <Skeleton.Line size={props.size ?? 'sm'} width={64} />
      </Skeleton.Root>
    </Show>
  );
}
