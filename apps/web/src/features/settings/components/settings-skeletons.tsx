import { Skeleton } from '@ui/components/Skeleton';
import { For, Show, useContext } from 'solid-js';
import { SettingsPageLayout, SettingsSheetContext } from '../primitives';

/**
 * Rows at the settings row geometry (56px, `px-4`): an optional leading icon
 * or avatar, a label with a sub-line, and an optional trailing control. Joins
 * an open Root, or opens one when given a label.
 */
export function SettingsRowsSkeleton(props: {
  label?: string;
  count?: number;
  leading?: 'icon' | 'avatar' | 'none';
  /** A control on the right, such as a button or toggle. */
  control?: 'button' | 'toggle' | 'none';
  class?: string;
}) {
  const rows = () => Array.from({ length: props.count ?? 3 }, (_, i) => i);
  const widths = ['2/5', '1/3', '1/2', '1/4'] as const;
  return (
    <Skeleton.Root
      label={props.label ?? 'Loading settings'}
      class={props.class}
    >
      <For each={rows()}>
        {(row) => (
          <span class="flex min-h-[56px] items-center gap-3 px-4 py-3">
            <Show when={props.leading === 'avatar'}>
              <Skeleton.Circle size={8} />
            </Show>
            <Show when={props.leading === 'icon'}>
              <Skeleton.Box radius="md" class="size-8" />
            </Show>
            <span class="flex min-w-0 flex-1 flex-col">
              <Skeleton.Line size="base" width={widths[row % widths.length]} />
              <Skeleton.Line size="xs" width="1/3" />
            </span>
            <Show when={(props.control ?? 'button') === 'button'}>
              <Skeleton.Box radius="full" class="h-8 w-20" />
            </Show>
            <Show when={props.control === 'toggle'}>
              <Skeleton.Box radius="full" class="h-5 w-9" />
            </Show>
          </span>
        )}
      </For>
    </Skeleton.Root>
  );
}

/** A button-sized placeholder for an action slot whose label isn't known yet. */
export function SettingsActionSkeleton(props: { label: string }) {
  return (
    <Skeleton.Root label={props.label}>
      <Skeleton.Box radius="full" class="h-8 w-24" />
    </Skeleton.Root>
  );
}

/** A select-shaped placeholder while its options load. */
export function SettingsSelectSkeleton(props: { label: string }) {
  return (
    <Skeleton.Root label={props.label}>
      <Skeleton.Box radius="full" class="h-8 w-48 max-w-full" />
    </Skeleton.Root>
  );
}

/**
 * A settings page while it loads, in the same column as the content.
 */
export function SettingsPageSkeleton(props: { label?: string }) {
  const inSheet = useContext(SettingsSheetContext);
  return (
    <SettingsPageLayout>
      <Skeleton.Root label={props.label ?? 'Loading settings'}>
        <Show when={!inSheet}>
          <Skeleton.Line size="title" width={160} class="mb-6" />
        </Show>
        <Skeleton.Line size="base" width={112} class="mb-2" />
        <span class="block rounded-xl border border-edge-muted">
          <SettingsRowsSkeleton count={3} control="none" />
        </span>
      </Skeleton.Root>
    </SettingsPageLayout>
  );
}
