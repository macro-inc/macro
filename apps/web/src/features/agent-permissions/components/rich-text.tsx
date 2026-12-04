import { For } from 'solid-js';
import type { Segment } from './wording';

/** A sentence with its verbs and the things they touch in accent ink. */
export function RichText(props: { segments: readonly Segment[] }) {
  return (
    <For each={props.segments}>
      {(segment) =>
        segment.highlight ? (
          <span class="text-accent">{segment.text}</span>
        ) : (
          segment.text
        )
      }
    </For>
  );
}
