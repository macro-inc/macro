import { liveThemeMode } from '@app/features/theme/signals/themeSignals';
import { type JSX, Show } from 'solid-js';
import { InvertUtil } from './InvertUtil';
import { Layer } from './Layer';

/**
 * The user bubble's palette: inverted in the light theme, a raised layer in
 * the dark one. Anything drawn as the bubble (a pinned copy of it) paints
 * `bg-surface text-ink` inside this.
 */
export function UserMessageBubbleSurface(props: { children: JSX.Element }) {
  return (
    <Show
      when={liveThemeMode() === 'light'}
      fallback={<Layer depth={3}>{props.children}</Layer>}
    >
      <InvertUtil>{props.children}</InvertUtil>
    </Show>
  );
}

/** Shared user prompt bubble for the production chat and agent transcripts. */
export function UserMessageBubble(props: { children: JSX.Element }) {
  return (
    <UserMessageBubbleSurface>
      <div
        data-user-message-bubble
        class="relative ml-auto w-fit min-w-0 max-w-[85%] rounded-3xl bg-surface text-ink px-4 py-2.5 whitespace-pre-wrap wrap-break-word [&_.md>:first-child]:mt-0! [&_.md>:last-child]:mb-0!"
      >
        {props.children}
      </div>
    </UserMessageBubbleSurface>
  );
}
