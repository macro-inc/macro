import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSignal } from 'solid-js';

/** The tab of a source that has no tab of its own: its snapshot, as JSON. */
export function GenericTab(props: { client: DevtoolsClient; source: string }) {
  const [snapshot, setSnapshot] = createSignal<Json>();

  const load = async () => {
    setSnapshot(await props.client.snapshot(props.source));
  };
  fireAndForget(load(), 'devtools');

  return (
    <pre class="min-h-0 flex-1 overflow-auto p-3 font-mono text-xs">
      {JSON.stringify(snapshot(), null, 2)}
    </pre>
  );
}
