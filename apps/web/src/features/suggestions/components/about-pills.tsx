import { For } from 'solid-js';
import type { SuggestionItemParts } from '../context/suggestions-source';
import type { SuggestionTarget } from '../core/suggestion';

/**
 * The items a suggestion is about as pills on one line, which scrolls
 * sideways when they don't fit. Each opens its item; one the viewer can't
 * read shows nothing, and takes no room. `from` is who wrote the first.
 */
export function AboutPills(props: {
  about: SuggestionTarget[];
  from?: string;
  parts: SuggestionItemParts;
  onOpen(target: SuggestionTarget): void;
}) {
  return (
    <ul
      class="scrollbar-hidden m-0 hidden list-none gap-1.5 overflow-x-auto p-0 has-[button]:flex"
      data-suggestion-about
    >
      <For each={props.about}>
        {(target, index) => (
          <li class="hidden h-6 max-w-72 shrink-0 items-center rounded-full border border-edge bg-hover pr-2.5 pl-2 text-xs text-ink-muted has-[button]:flex">
            <props.parts.Source
              target={target}
              from={index() === 0 ? props.from : undefined}
              onOpen={() => props.onOpen(target)}
            />
          </li>
        )}
      </For>
    </ul>
  );
}
