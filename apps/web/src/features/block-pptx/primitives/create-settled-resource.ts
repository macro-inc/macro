import { Telemetry } from '@macro-inc/observability';
import { type Accessor, createResource, type Resource } from 'solid-js';

/**
 * A resource whose value is read without suspending: `undefined` until the
 * first load settles, then the latest value, kept through later loads.
 *
 * In the app the editor sits under split-layout's `<Suspense>`, and a plain
 * resource read while a load is pending detaches the whole block until it
 * settles. A slide show detached that way leaves full screen, which ends the
 * show. A failed load is reported under `surface` and reads as `undefined`.
 */
export function createSettledResource<Source, Value>(
  source: Accessor<Source | false | null | undefined>,
  fetcher: (source: Source) => Promise<Value>,
  surface: string
): [settled: Accessor<Value | undefined>, resource: Resource<Value>] {
  const [resource] = createResource(source, async (value: Source) => {
    try {
      return await fetcher(value);
    } catch (error) {
      Telemetry.error(error, { surface });
      throw error;
    }
  });
  const settled = () =>
    resource.state === 'ready' || resource.state === 'refreshing'
      ? resource.latest
      : undefined;
  return [settled, resource];
}
