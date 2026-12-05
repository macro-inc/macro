import { For } from 'solid-js';
import type { MethodInfo } from '../core/model';
import { kindName } from './wording';

/** SDK methods, one per line: kind, method key, and what it does. */
export function MethodList(props: { methods: readonly MethodInfo[] }) {
  return (
    <ul class="flex min-w-0 flex-col gap-1">
      <For each={props.methods}>
        {(method) => (
          <li
            class="flex min-w-0 items-baseline gap-2 text-xs leading-5"
            data-method={method.method}
          >
            <span class="w-12 shrink-0 text-ink-muted">
              {kindName(method.kind)}
            </span>
            <code class="shrink-0 font-mono text-ink">{method.method}</code>
            <span class="min-w-0 truncate text-ink-muted">
              {method.summary}
            </span>
          </li>
        )}
      </For>
    </ul>
  );
}
