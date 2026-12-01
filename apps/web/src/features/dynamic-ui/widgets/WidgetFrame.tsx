import { Card } from '@app/features/agent-cards/components/kit/card';
import { cn } from '@ui';
import { type JSX, type ParentProps, Show } from 'solid-js';

/**
 * The card a generative widget sits in: the agent chat's card, wide, with
 * the widget's title over an optional subtitle. The summary names the card
 * for screen readers; the widget already shows what it says.
 */
export function WidgetFrame(
  props: ParentProps<{
    /** Names the widget for `data-generative-widget`, for tests and tooling. */
    kind: string;
    title?: string | null;
    subtitle?: string | null;
    summary?: string | null;
    /** Beside the title: a count, a badge. */
    trailing?: JSX.Element;
    /** The body draws to the card's edges (a table). */
    flush?: boolean;
    class?: string;
  }>
) {
  const label = () => props.title || props.summary || undefined;
  return (
    <Card
      width="wide"
      region={label()}
      class={props.class}
      data-agent-card={`generative-${props.kind}`}
    >
      <div data-generative-widget={props.kind} class="flex min-w-0 flex-col">
        <Show when={props.title || props.trailing}>
          <header class="flex min-w-0 items-start gap-3 px-4 pt-3.5">
            <div class="flex min-w-0 flex-1 flex-col gap-0.5">
              <Show when={props.title}>
                <h3 class="text-sm font-semibold leading-5 text-ink wrap-break-word">
                  {props.title}
                </h3>
              </Show>
              <Show when={props.subtitle}>
                <p class="text-xs leading-4 text-ink-muted wrap-break-word">
                  {props.subtitle}
                </p>
              </Show>
            </div>
            <Show when={props.trailing}>
              <div class="flex shrink-0 items-center gap-2 pt-0.5">
                {props.trailing}
              </div>
            </Show>
          </header>
        </Show>
        <Show when={props.summary && props.title}>
          <p class="sr-only">{props.summary}</p>
        </Show>
        <div
          class={cn(
            'min-w-0',
            props.flush ? 'pt-3' : 'p-4',
            props.flush && !props.title && !props.trailing && 'pt-0',
            !props.flush && (props.title || props.trailing) && 'pt-3'
          )}
        >
          {props.children}
        </div>
      </div>
    </Card>
  );
}
