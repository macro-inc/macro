import ArrowUpRightIcon from '@icon/system/regular/arrow-up-right.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { cn } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';
import {
  type ChainNode,
  type ChainRoutine,
  type ChainRun,
  chainOutcomeLabel,
  chainRoutineName,
  chainTree,
  hiddenRunsLabel,
  isChainNodeFor,
  type RunChain,
  runsStartedBy,
  viaLabel,
} from '../core/cascade';

type ChainProps = {
  chain: RunChain;
  /** The run (or "Not started" record) the page shows. */
  recordId: string;
  /** Opens one of the reader's routines. */
  onOpenRoutine?: (id: string) => void;
};

function clockTime(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? ''
    : date.toLocaleTimeString(undefined, {
        hour: 'numeric',
        minute: '2-digit',
      });
}

/** A routine's name, a link when the reader owns it. */
function RoutineName(props: {
  routine: ChainRoutine;
  onOpenRoutine?: (id: string) => void;
  class?: string;
}) {
  const name = () => chainRoutineName(props.routine);
  const open = () => {
    const id = props.routine.routineId;
    const open = props.onOpenRoutine;
    return id && open ? () => open(id) : undefined;
  };
  return (
    <Show
      when={open()}
      fallback={
        <span class={cn('min-w-0 truncate', props.class)}>{name()}</span>
      }
    >
      {(open) => (
        <button
          type="button"
          class={cn(
            'min-w-0 truncate text-left underline-offset-2 not-touch:hover:underline',
            props.class
          )}
          onClick={() => open()()}
        >
          {name()}
        </button>
      )}
    </Show>
  );
}

/** A run's state in a chain, refusals in the failure color. */
function ChainOutcome(props: { run: ChainRun }) {
  return (
    <span
      class={cn(
        'shrink-0 text-xs',
        props.run.outcome === 'admitted' ? 'text-ink-muted' : 'text-failure'
      )}
    >
      {chainOutcomeLabel(props.run)}
    </span>
  );
}

/** The runs this run started, or was kept from starting. */
export function RunStartedList(props: ChainProps) {
  const started = () => runsStartedBy(props.chain, props.recordId);
  return (
    <Show when={started().length > 0}>
      <section aria-label="Started" class="grid gap-1.5">
        <h3 class="text-xs font-medium text-ink-muted">Started</h3>
        <ul class="grid gap-1">
          <For each={started()}>
            {(run) => (
              <li class="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5 text-sm">
                <RoutineName
                  routine={run}
                  onOpenRoutine={props.onOpenRoutine}
                  class="font-medium text-ink"
                />
                <span class="text-xs text-ink-muted">
                  {viaLabel(run.via)} · {clockTime(run.createdAt)}
                </span>
                <ChainOutcome run={run} />
              </li>
            )}
          </For>
        </ul>
      </section>
    </Show>
  );
}

function ChainBranch(props: ChainProps & { node: ChainNode; depth: number }) {
  const current = () => isChainNodeFor(props.node, props.recordId);
  return (
    <li class="grid min-w-0 gap-1">
      <div
        class={cn(
          'flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-0.5 rounded-md px-2 py-1 text-sm',
          current() && 'bg-list-highlighted'
        )}
        aria-current={current() ? 'true' : undefined}
      >
        <RoutineName
          routine={props.node.routine}
          onOpenRoutine={props.onOpenRoutine}
          class="text-ink"
        />
        <Show
          when={props.node.run}
          fallback={
            <span class="text-xs text-ink-muted">started the chain</span>
          }
        >
          {(run) => (
            <>
              <span class="text-xs tabular-nums text-ink-muted">
                {clockTime(run().createdAt)}
              </span>
              <ChainOutcome run={run()} />
            </>
          )}
        </Show>
        <Show when={current()}>
          <span class="text-xs font-medium text-ink-muted">← this run</span>
        </Show>
      </div>
      <Show
        when={
          props.node.children.length > 0 ||
          props.node.detached.length > 0 ||
          (props.depth === 0 && props.chain.hiddenRuns > 0)
        }
      >
        <ul class="ml-3 grid min-w-0 gap-1 border-l border-edge pl-2">
          <For each={props.node.children}>
            {(child) => (
              <ChainBranch {...props} node={child} depth={props.depth + 1} />
            )}
          </For>
          {/* The runs the reader isn't shown, then those of theirs they led to. */}
          <Show when={props.depth === 0 && props.chain.hiddenRuns > 0}>
            <li class="px-2 py-1 text-xs text-ink-muted">
              {hiddenRunsLabel(props.chain.hiddenRuns)}
            </li>
          </Show>
          <For each={props.node.detached}>
            {(child) => (
              <ChainBranch {...props} node={child} depth={props.depth + 1} />
            )}
          </For>
        </ul>
      </Show>
    </li>
  );
}

/**
 * The whole chain as a small tree from its first run, this run marked and
 * refused triggers in the failure color. Collapsed until asked for, unless
 * `open` says otherwise.
 */
export function RunChainView(props: ChainProps & { open?: boolean }) {
  const [open, setOpen] = createSignal(props.open ?? false);
  const tree = () => chainTree(props.chain);
  return (
    <Show when={props.chain.runs.length > 0 || props.chain.hiddenRuns > 0}>
      <section aria-label="Chain" class="grid gap-1.5">
        <button
          type="button"
          class="flex w-fit items-center gap-1 text-xs font-medium text-ink-muted not-touch:hover:text-ink"
          aria-expanded={open()}
          onClick={() => setOpen(!open())}
        >
          View chain
          <CaretDownIcon
            class={cn('size-3 transition-transform', open() && 'rotate-180')}
          />
        </button>
        <Show when={open()}>
          <ul aria-label="Chain of routines" class="grid min-w-0 gap-1">
            <ChainBranch {...props} node={tree()} depth={0} />
          </ul>
        </Show>
      </section>
    </Show>
  );
}

/**
 * "Started by Triage inbox", linking to the routine when the reader owns it,
 * with where the run sits in its chain.
 */
export function RunStartedBy(props: {
  /** "Started by", or "Triggered by" for a trigger that started nothing. */
  label: string;
  name: string;
  /** Hops from the chain's first run. */
  depth?: number;
  onOpen?: () => void;
}): JSX.Element {
  return (
    <span class="flex min-w-0 flex-wrap items-center gap-x-1 text-xs text-ink-muted">
      {props.label}
      <Show when={props.onOpen} fallback={<span>{props.name}</span>}>
        {(open) => (
          <button
            type="button"
            class="inline-flex items-center gap-0.5 font-medium text-ink underline-offset-2 not-touch:hover:underline"
            onClick={() => open()()}
          >
            {props.name}
            <ArrowUpRightIcon class="size-3" />
          </button>
        )}
      </Show>
      <Show when={props.depth}>
        {(depth) => <span>· step {depth() + 1} of a chain</span>}
      </Show>
    </span>
  );
}
