import type { Json } from '@app/lib/devtools';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import CopyIcon from '@icon/system/regular/copy.svg';
import { CopyButton, cn } from '@ui';
import { createSignal, For, Show } from 'solid-js';

/** How many levels start open, counted from the root. */
const OPEN_DEPTH = 1;

type Name = string | number;

/** The keys of an object or the indexes of an array. Empty for any other value. */
function childNames(value: Json): Name[] {
  if (Array.isArray(value)) return value.map((_, index) => index);
  if (value !== null && typeof value === 'object') return Object.keys(value);
  return [];
}

function childOf(value: Json, name: Name): Json {
  if (Array.isArray(value)) return value[Number(name)] ?? null;
  if (value !== null && typeof value === 'object') return value[name] ?? null;
  return null;
}

function valueClass(value: Json): string {
  if (typeof value === 'string') return 'text-success';
  if (typeof value === 'number') return 'text-accent';
  return 'text-ink-muted';
}

function JsonNode(props: { name?: Name; value: Json; depth: number }) {
  const [open, setOpen] = createSignal(props.depth < OPEN_DEPTH);
  // By name, so a node stays open when a refresh brings a new value.
  const names = () => childNames(props.value);

  const label = () => (
    <Show when={props.name !== undefined}>
      <span class="text-ink">
        {typeof props.name === 'string'
          ? JSON.stringify(props.name)
          : props.name}
      </span>
      {': '}
    </Show>
  );

  return (
    <Show
      when={names().length > 0}
      fallback={
        <div class="whitespace-pre-wrap break-all pl-4">
          {label()}
          <span class={valueClass(props.value)}>
            {JSON.stringify(props.value)}
          </span>
        </div>
      }
    >
      <button
        type="button"
        class="flex items-center gap-1 text-left text-ink-muted hover:text-ink"
        aria-expanded={open()}
        onClick={() => setOpen(!open())}
      >
        <CaretDownIcon
          class={cn('size-3 shrink-0', !open() && '-rotate-90')}
          aria-hidden="true"
        />
        <span>
          {label()}
          {Array.isArray(props.value)
            ? `[${names().length}]`
            : `{${names().length}}`}
        </span>
      </button>
      <Show when={open()}>
        <div class="ml-1.5 border-l border-edge-muted pl-2.5">
          <For each={names()}>
            {(name) => (
              <JsonNode
                name={name}
                value={childOf(props.value, name)}
                depth={props.depth + 1}
              />
            )}
          </For>
        </div>
      </Show>
    </Show>
  );
}

/** A collapsible view of a JSON value, with a button that copies it as text. */
export function JsonTree(props: { value: Json; class?: string }) {
  return (
    <div
      class={cn('flex items-start gap-1 font-mono text-xs', props.class)}
      data-testid="devtools-json-tree"
    >
      <div class="min-w-0 flex-1">
        <JsonNode value={props.value} depth={0} />
      </div>
      <CopyButton
        variant="ghost"
        size="icon-xs"
        aria-label="Copy JSON"
        tooltip="Copy JSON"
        icon={<CopyIcon class="size-3" />}
        onClick={() =>
          navigator.clipboard.writeText(JSON.stringify(props.value, null, 2))
        }
      />
    </div>
  );
}
