/**
 * The devtools core: sources report events here, and the devtools UI reads
 * them through a `DevtoolsClient`.
 *
 * Any part of the app may import this module, so it ships in the startup
 * bundle. Keep it free of Solid, JSX and imports from `features/`.
 */
import type {
  DevtoolsClient,
  DevtoolsEvent,
  DevtoolsSource,
  DevtoolsSourceInfo,
  Json,
  Level,
} from './types';

const DEFAULT_BUFFER_SIZE = 500;
const LATCH_KEY = 'macro:devtools:active';

type Listener = (event: DevtoolsEvent) => void;

/**
 * One source id's events and listeners. It can exist without a source: an
 * event or a subscription can arrive before the source registers.
 */
type Channel = {
  source?: DevtoolsSource;
  capacity: number;
  /** A ring buffer. Once it is full, `oldest` is the index the next event replaces. */
  events: DevtoolsEvent[];
  oldest: number;
  listeners: Set<Listener>;
  /** True while the listeners are being told about an event. */
  notifying: boolean;
};

const channels = new Map<string, Channel>();
let active = false;
let lastSeq = 0;

function channelFor(id: string): Channel {
  let channel = channels.get(id);
  if (!channel) {
    channel = {
      capacity: DEFAULT_BUFFER_SIZE,
      events: [],
      oldest: 0,
      listeners: new Set(),
      notifying: false,
    };
    channels.set(id, channel);
  }
  return channel;
}

function eventsOldestFirst(channel: Channel): DevtoolsEvent[] {
  return [
    ...channel.events.slice(channel.oldest),
    ...channel.events.slice(0, channel.oldest),
  ];
}

function bufferCapacity(source: DevtoolsSource): number {
  const size = source.bufferSize;
  return size !== undefined && Number.isFinite(size) && size >= 1
    ? Math.floor(size)
    : DEFAULT_BUFFER_SIZE;
}

/**
 * Adds a source to devtools and returns the function that removes it. Events
 * already buffered under the id stay, cut to the newest `bufferSize`.
 */
export function registerDevtoolsSource(source: DevtoolsSource): () => void {
  const channel = channelFor(source.id);
  channel.source = source;
  channel.capacity = bufferCapacity(source);
  channel.events = eventsOldestFirst(channel).slice(-channel.capacity);
  channel.oldest = 0;

  return () => {
    // A newer registration under the same id (a hot reload) stays.
    if (channel.source === source) channel.source = undefined;
  };
}

/**
 * Reports an event to devtools. Does nothing unless devtools is active, and
 * never throws, so it is safe on any code path. `data` is kept as passed:
 * don't change it afterwards.
 */
export function devtoolsEvent(
  source: string,
  name: string,
  data?: Json,
  level: Level = 'info'
): void {
  if (!active) return;

  lastSeq += 1;
  const event: DevtoolsEvent = {
    seq: lastSeq,
    at: Date.now(),
    source,
    level,
    name,
    data,
  };

  const channel = channelFor(source);
  if (channel.events.length < channel.capacity) {
    channel.events.push(event);
  } else {
    channel.events[channel.oldest] = event;
    channel.oldest = (channel.oldest + 1) % channel.capacity;
  }

  // A listener can cause a new event for its own source: a logs listener
  // that logs, for one. That event is buffered above but not announced, or
  // the listener and the source would call each other without end.
  if (channel.notifying) return;

  channel.notifying = true;
  for (const listener of channel.listeners) {
    try {
      listener(event);
    } catch {
      // A listener is devtools UI code: its failure must not reach the app
      // code that reported the event.
    }
  }
  channel.notifying = false;
}

/**
 * Drops the events buffered for a source. Listeners are not told: a view that
 * shows the events empties itself.
 */
export function clearDevtoolsEvents(source: string): void {
  const channel = channels.get(source);
  if (!channel) return;
  channel.events = [];
  channel.oldest = 0;
}

/** Whether devtools is recording events. False at the start of every visit. */
export function devtoolsActive(): boolean {
  return active;
}

/** Turns recording on or off, and writes the latch so the next visit knows. */
export function setDevtoolsActive(on: boolean): void {
  active = on;

  // Reading `localStorage` itself throws where the browser blocks storage,
  // and a worker has none.
  try {
    if (on) {
      globalThis.localStorage?.setItem(LATCH_KEY, 'true');
    } else {
      globalThis.localStorage?.removeItem(LATCH_KEY);
    }
  } catch {
    // Storage may be blocked or full. Recording still works for this visit.
  }
}

/**
 * Whether devtools was left on. At startup that means it was on at the last
 * visit, before the flag and the user's permissions are known.
 */
export function devtoolsLatched(): boolean {
  try {
    return globalThis.localStorage?.getItem(LATCH_KEY) === 'true';
  } catch {
    return false;
  }
}

/** A client for the sources registered in this page. */
export function createLocalClient(): DevtoolsClient {
  return {
    kind: 'local',

    sources() {
      const infos: DevtoolsSourceInfo[] = [];
      for (const { source } of channels.values()) {
        if (!source) continue;
        infos.push({
          id: source.id,
          title: source.title,
          actions: Object.keys(source.actions ?? {}),
        });
      }
      return Promise.resolve(infos);
    },

    async snapshot(id) {
      const snapshot = await channels.get(id)?.source?.snapshot?.();
      return snapshot ?? null;
    },

    events(id, opts) {
      const channel = channels.get(id);
      const events = channel ? eventsOldestFirst(channel) : [];
      const afterSeq = opts?.afterSeq;
      if (afterSeq === undefined) return Promise.resolve(events);
      return Promise.resolve(events.filter((event) => event.seq > afterSeq));
    },

    subscribe(id, listener) {
      const { listeners } = channelFor(id);
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },

    async act(id, action, args = null) {
      const actions = channels.get(id)?.source?.actions;
      if (!actions || !Object.hasOwn(actions, action)) {
        throw new Error(`devtools source "${id}" has no action "${action}"`);
      }
      return await actions[action](args);
    },
  };
}
