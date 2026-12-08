import { Card, cn } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { RoutineTemplate } from '../core/routine-templates';
import { surfaceLook } from './routine-template-strip';

/** Shared compact card for suggestions and starter templates. */
export function CompactRoutineCard(
  props: ParentProps<{
    title: string;
    surface: RoutineTemplate['surfaces'][number];
    summary: string;
    notice?: JSX.Element;
    placement?: 'dialog';
  }>
) {
  const look = () => surfaceLook(props.surface);
  const inDialog = () => props.placement === 'dialog';
  return (
    <li class="min-w-0">
      <Card
        variant={inDialog() ? 'filled' : 'raised'}
        depth={inDialog() ? 3 : undefined}
        class={cn(
          'flex h-full min-w-0 flex-col gap-2 p-3.5',
          !inDialog() && 'z-[1]'
        )}
      >
        <div class="flex min-w-0 items-start gap-2">
          <Dynamic
            component={look().icon}
            class={cn('mt-0.5 size-4 shrink-0', look().tint)}
            aria-hidden="true"
          />
          <h3 class="min-w-0 break-words text-sm font-medium text-ink">
            {props.title}
          </h3>
        </div>
        <Show when={props.summary}>
          <p class="line-clamp-2 break-words text-xs leading-5 text-ink-muted">
            {props.summary}
          </p>
        </Show>
        {props.notice}
        <div class="mt-auto flex flex-wrap items-center justify-end gap-1.5 pt-1">
          {props.children}
        </div>
      </Card>
    </li>
  );
}
