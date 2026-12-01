import { cn } from '@ui';
import { type JSX, Show } from 'solid-js';

/** How the teammate is doing, as one dot colour. */
export type TeammateTone = 'live' | 'busy' | 'idle' | 'attention';

/**
 * The sidebar's head: the teammate's face large, its name, what it does and
 * how it is doing. The face is whatever avatar the caller renders.
 */
export function TeammateIdentity(props: {
  face: JSX.Element;
  name: string;
  role: string;
  status: string;
  tone: TeammateTone;
  /** Smaller on phones, where the sheet is short. */
  compact?: boolean;
}) {
  return (
    <header class="flex flex-col items-center gap-1 px-4 pt-6 pb-4 text-center">
      <div
        class={cn(
          'relative mb-2 shrink-0',
          props.compact ? 'size-20' : 'size-24'
        )}
      >
        {props.face}
        <span
          aria-hidden="true"
          data-teammate-tone={props.tone}
          class={cn(
            'absolute right-1 bottom-1 size-3.5 rounded-full ring-2 ring-surface',
            props.tone === 'live' && 'bg-success',
            props.tone === 'busy' && 'bg-accent',
            props.tone === 'idle' && 'bg-ink-extra-muted',
            props.tone === 'attention' && 'bg-failure'
          )}
        />
      </div>
      <h2 class="max-w-full truncate text-lg font-semibold text-ink">
        {props.name}
      </h2>
      <Show when={props.role}>
        <p class="line-clamp-2 max-w-full text-sm text-ink-muted">
          {props.role}
        </p>
      </Show>
      <p
        role="status"
        class={cn(
          'text-sm',
          props.tone === 'live' && 'text-success',
          props.tone === 'attention' && 'text-failure',
          (props.tone === 'idle' || props.tone === 'busy') && 'text-ink-muted'
        )}
      >
        {props.status}
      </p>
    </header>
  );
}
