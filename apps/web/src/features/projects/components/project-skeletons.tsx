import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';
import type { ProjectSection } from '../core/project';

export function ProjectDescriptionSkeleton() {
  return (
    <Skeleton.Root label="Loading project description" class="min-h-24">
      <Skeleton.Text
        lines={3}
        size="base"
        widths={['4/5', '3/5', '2/5']}
        class="max-w-lg"
      />
    </Skeleton.Root>
  );
}

/** Matches the overview's content width, insets, and wrapping property pills. */
export function ProjectContentSkeleton(props: { section: ProjectSection }) {
  return (
    <Skeleton.Root label="Loading project" class="h-full overflow-y-auto">
      <Show
        when={props.section === 'overview'}
        fallback={
          <Show
            when={props.section === 'time'}
            fallback={<ProjectTasksSkeleton />}
          >
            <ProjectTimeSkeleton />
          </Show>
        }
      >
        <span class="block px-6 pb-8 pt-12 touch:pt-[calc(var(--mobile-content-inset-top,0px)+1.5rem)]">
          <span class="mx-auto block max-w-3xl">
            <Skeleton.Line size="title" width={288} class="max-w-full" />
            <span class="mb-6 mt-3 flex flex-wrap items-center gap-2">
              <Skeleton.Box radius="full" class="h-6 w-28" />
              <Skeleton.Box radius="full" class="h-6 w-24" />
              <Skeleton.Box radius="full" class="h-6 w-20" />
              <Skeleton.Box radius="full" class="h-6 w-28" />
            </span>
            <Skeleton.Text
              lines={3}
              size="base"
              widths={['full', '4/5', '3/5']}
              class="min-h-24 max-w-lg"
            />
            <span class="mt-6 flex flex-col gap-4">
              <Skeleton.Line size="sm" width={96} />
              <span class="flex gap-3">
                <Skeleton.Circle size={8} />
                <span class="min-w-0 flex-1">
                  <Skeleton.Line size="sm" width={144} />
                  <Skeleton.Line size="sm" width="2/3" class="max-w-sm" />
                </span>
              </span>
              <Skeleton.Box radius="lg" class="h-12 w-full" />
            </span>
          </span>
        </span>
      </Show>
    </Skeleton.Root>
  );
}

function ProjectTasksSkeleton() {
  return (
    <span class="flex flex-col gap-6 px-4 py-2 touch:pt-[calc(var(--mobile-content-inset-top,0px)+0.5rem)]">
      <span class="flex h-8 items-center gap-3">
        <Skeleton.Circle size={8} />
        <span class="ml-auto flex shrink-0 gap-2">
          <Skeleton.Box
            radius="full"
            class="h-8 w-32 mobile:w-8 mobile:rounded-full"
          />
          <Skeleton.Box radius="full" class="h-8 w-24 touch:hidden" />
        </span>
      </span>
      <Skeleton.Box radius="lg" class="h-7 w-full" />
      <For each={[0, 1, 2, 3]}>
        {() => (
          <span class="flex items-center gap-4 px-3">
            <Skeleton.Box radius="sm" class="size-4" />
            <Skeleton.Line size="sm" width="2/5" />
            <Skeleton.Box radius="full" class="ml-auto h-5 w-20" />
            <Skeleton.Box radius="full" class="h-5 w-24 touch:hidden" />
          </span>
        )}
      </For>
    </span>
  );
}

/** Matches the Time tab: its control row, three figures and breakdown rows. */
function ProjectTimeSkeleton() {
  return (
    <span class="flex flex-col touch:pt-[calc(var(--mobile-content-inset-top,0px)+0.5rem)]">
      <span class="flex h-12 items-center gap-3 px-4 py-2">
        <Skeleton.Box radius="full" class="h-8 w-28" />
        <span class="ml-auto flex shrink-0 gap-2">
          <Skeleton.Box radius="full" class="h-8 w-44" />
          <Skeleton.Box radius="full" class="h-8 w-28" />
        </span>
      </span>
      <span class="block px-6 pt-6">
        <span class="mx-auto flex max-w-3xl flex-col gap-6">
          <span class="grid grid-cols-3 gap-6">
            <For each={[0, 1, 2]}>
              {() => (
                <span class="flex flex-col">
                  <Skeleton.Line size="xs" width={96} />
                  <Skeleton.Line size="lg" width={80} />
                </span>
              )}
            </For>
          </span>
          <For each={[0, 1, 2, 3]}>
            {() => (
              <span class="flex items-center gap-3 px-2">
                <Skeleton.Circle size={5} />
                <Skeleton.Line size="sm" width="2/5" />
                <Skeleton.Line size="xs" width={56} class="ml-auto" />
              </span>
            )}
          </For>
        </span>
      </span>
    </span>
  );
}

/** Project list rows before the first page: icon, name, progress and date. */
export function ProjectRowsSkeleton(props: { label?: string }) {
  return (
    <Skeleton.List
      label={props.label ?? 'Loading projects'}
      count={8}
      variant="entity"
      class="min-h-0 flex-1 overflow-hidden px-2"
    />
  );
}

/** A project block while its code loads: the overview. */
export function ProjectOverviewSkeleton() {
  return <ProjectContentSkeleton section="overview" />;
}
