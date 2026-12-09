import type { DevtoolsClient, DevtoolsEvent } from '@app/lib/devtools';
import { REPLAY_SOURCE } from '../core/replay';
import type { CaptureFile } from './capture-file';

function newerThan(events: DevtoolsEvent[], afterSeq: number | undefined) {
  if (afterSeq === undefined) return events;
  return events.filter((event) => event.seq > afterSeq);
}

/**
 * A client that answers from a capture file. Nothing in it is live: no event
 * arrives and no action runs.
 *
 * It also answers for `REPLAY_SOURCE`, which `sources()` does not list: the
 * snapshot is the file's recording, and the events are those of every source
 * in the order they were reported. The Capture tab replays a file from both.
 */
export function createFileClient(capture: CaptureFile): DevtoolsClient {
  const sources = new Map(capture.sources.map((source) => [source.id, source]));
  // `seq` is one counter for all sources, so it orders them into one timeline.
  const timeline = capture.sources
    .flatMap((source) => source.events)
    .sort((a, b) => a.seq - b.seq);

  return {
    kind: 'file',

    async sources() {
      return capture.sources.map(({ id, title }) => ({
        id,
        title,
        actions: [],
      }));
    },

    async snapshot(id) {
      if (id === REPLAY_SOURCE) return { rrweb: capture.rrweb };
      return sources.get(id)?.snapshot ?? null;
    },

    async events(id, opts) {
      const events =
        id === REPLAY_SOURCE ? timeline : (sources.get(id)?.events ?? []);
      return newerThan(events, opts?.afterSeq);
    },

    subscribe() {
      return () => {};
    },

    async act(id, action) {
      throw new Error(`a capture file cannot run "${action}" on "${id}"`);
    },
  };
}
