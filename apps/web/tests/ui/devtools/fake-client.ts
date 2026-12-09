import type {
  DevtoolsClient,
  DevtoolsEvent,
  Json,
} from '../../../src/lib/devtools';

/** One fake source. Each `<id>/fixture.ts` default-exports one. */
export type DevtoolsFixture = {
  id: string;
  title: string;
  snapshot?: Json;
  /** The events the source has buffered, oldest first. */
  events?: DevtoolsEvent[];
  actions?: Record<string, (args: Json) => Json>;
};

export type FakeDevtoolsClient = DevtoolsClient & {
  /** Reports an event, as a live source would. */
  emit: (event: DevtoolsEvent) => void;
};

/** The kind that the page's URL asks for with `?client=remote`, or `local`. */
function requestedKind(): DevtoolsClient['kind'] {
  const asked = new URLSearchParams(location.search).get('client');
  return asked === 'remote' || asked === 'file' ? asked : 'local';
}

/**
 * A client over `fixtures` that answers as the page's own client does. A spec
 * for a tab that shows less on another client opens the page with `?client=`.
 */
export function createFakeClient(
  fixtures: DevtoolsFixture[],
  kind: DevtoolsClient['kind'] = requestedKind()
): FakeDevtoolsClient {
  const sources = new Map(fixtures.map((fixture) => [fixture.id, fixture]));
  const events = new Map(
    fixtures.map((fixture) => [fixture.id, [...(fixture.events ?? [])]])
  );
  const listeners = new Map<string, Set<(event: DevtoolsEvent) => void>>();

  return {
    kind,

    async sources() {
      return fixtures.map((fixture) => ({
        id: fixture.id,
        title: fixture.title,
        actions: Object.keys(fixture.actions ?? {}),
      }));
    },

    async snapshot(id) {
      return sources.get(id)?.snapshot ?? null;
    },

    async events(id, opts) {
      const afterSeq = opts?.afterSeq ?? Number.NEGATIVE_INFINITY;
      return (events.get(id) ?? []).filter((event) => event.seq > afterSeq);
    },

    subscribe(id, listener) {
      const subscribed = listeners.get(id) ?? new Set();
      listeners.set(id, subscribed);
      subscribed.add(listener);
      return () => subscribed.delete(listener);
    },

    async act(id, action, args = null) {
      const run = sources.get(id)?.actions?.[action];
      if (!run) throw new Error(`fixture "${id}" has no action "${action}"`);
      return run(args);
    },

    emit(event) {
      events.get(event.source)?.push(event);
      for (const listener of listeners.get(event.source) ?? []) listener(event);
    },
  };
}
