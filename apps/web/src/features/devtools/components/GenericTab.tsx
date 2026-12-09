import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, Input } from '@ui';
import { Result, ResultAsync } from 'neverthrow';
import { createSignal, For, Show } from 'solid-js';
import { EventTable } from './EventTable';
import { JsonTree } from './JsonTree';

/** What the last action answered: its result, or its error's message. */
type ActionOutcome = { action: string; failed: boolean; value: Json };

const errorMessage = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

const parseArgument = Result.fromThrowable(
  (text: string): Json => (text.trim() === '' ? null : JSON.parse(text)),
  () => 'The argument is not valid JSON.'
);

/**
 * The tab of a source that has no tab of its own: its snapshot, its actions
 * and its events.
 */
export function GenericTab(props: { client: DevtoolsClient; source: string }) {
  /** The last snapshot read, and why the newest read failed, if it did. */
  const [snapshot, setSnapshot] = createSignal<{ value: Json; error?: string }>(
    { value: null }
  );
  const [actions, setActions] = createSignal<string[]>([]);
  const [argument, setArgument] = createSignal('');
  const [outcome, setOutcome] = createSignal<ActionOutcome>();
  // A capture file holds what the sources reported. It has nothing to run.
  const canAct = () => props.client.kind !== 'file';
  let outcomeElement: HTMLDivElement | undefined;

  const refresh = async () => {
    const result = await ResultAsync.fromPromise(
      props.client.snapshot(props.source),
      errorMessage
    );
    setSnapshot((shown) =>
      result.match(
        (value) => ({ value }),
        (error) => ({ value: shown.value, error })
      )
    );
  };
  const loadActions = async () => {
    const sources = await props.client.sources();
    const source = sources.find((listed) => listed.id === props.source);
    setActions(source?.actions ?? []);
  };
  fireAndForget(refresh(), 'devtools');
  fireAndForget(loadActions(), 'devtools');

  const run = async (action: string) => {
    const result = await parseArgument(argument()).asyncAndThen((args) =>
      ResultAsync.fromPromise(
        props.client.act(props.source, action, args),
        errorMessage
      )
    );
    setOutcome(
      result.match<ActionOutcome>(
        (value) => ({ action, failed: false, value }),
        (message) => ({ action, failed: true, value: message })
      )
    );
    // The answer can be below the fold of the snapshot and actions area.
    outcomeElement?.scrollIntoView({ block: 'nearest' });
  };

  return (
    <div class="flex min-h-0 flex-1 flex-col text-xs">
      <div class="max-h-1/2 shrink-0 overflow-auto border-b border-edge-muted">
        <section class="flex flex-col gap-1 p-2">
          <div class="flex items-center justify-between">
            <h3 class="font-medium text-ink-muted">Snapshot</h3>
            <Button
              variant="ghost"
              size="xs"
              onClick={() => fireAndForget(refresh(), 'devtools')}
            >
              Refresh
            </Button>
          </div>
          <Show when={snapshot().error}>
            {(message) => (
              <p class="text-failure">The snapshot failed: {message()}</p>
            )}
          </Show>
          <JsonTree value={snapshot().value} />
        </section>
        <Show when={actions().length > 0}>
          <section class="flex flex-col gap-1 border-t border-edge-muted p-2">
            <h3 class="font-medium text-ink-muted">Actions</h3>
            <div class="flex flex-wrap items-center gap-1">
              <Input
                size="xs"
                class="min-w-24 flex-1"
                placeholder="Argument as JSON. Empty sends null."
                aria-label="Action argument"
                disabled={!canAct()}
                value={argument()}
                onInput={(event) => setArgument(event.currentTarget.value)}
              />
              <For each={actions()}>
                {(action) => (
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={!canAct()}
                    onClick={() => fireAndForget(run(action), 'devtools')}
                  >
                    {action}
                  </Button>
                )}
              </For>
            </div>
            <Show when={!canAct()}>
              <p class="text-ink-muted">A capture file cannot run actions.</p>
            </Show>
            <Show when={outcome()}>
              {(shown) => (
                <div ref={outcomeElement} data-testid="devtools-action-outcome">
                  <p class={shown().failed ? 'text-failure' : 'text-ink-muted'}>
                    {shown().action} {shown().failed ? 'failed' : 'returned'}
                  </p>
                  <JsonTree value={shown().value} />
                </div>
              )}
            </Show>
          </section>
        </Show>
      </div>
      <EventTable client={props.client} source={props.source} />
    </div>
  );
}
