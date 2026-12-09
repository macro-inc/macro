/** Everything that crosses a `DevtoolsClient` is JSON, so a capture file or another window can carry it. */
export type Json =
  | null
  | boolean
  | number
  | string
  | Json[]
  | { [key: string]: Json };

export type Level = 'debug' | 'info' | 'warn' | 'error';

export type DevtoolsEvent = {
  /** Rises by one per event across all sources, so events from several sources sort into one timeline. */
  seq: number;
  /** When the event was reported, in ms since the epoch. */
  at: number;
  source: string;
  level: Level;
  name: string;
  data?: Json;
};

/** A part of the app that reports to devtools. */
export type DevtoolsSource = {
  id: string;
  title: string;
  /** The source's current state, read when devtools asks. */
  snapshot?: () => Json | Promise<Json>;
  /** Things devtools can ask the source to do, by name. */
  actions?: Record<string, (args: Json) => Json | Promise<Json>>;
  /** How many of the newest events to keep. Default 500. */
  bufferSize?: number;
};

export type DevtoolsSourceInfo = {
  id: string;
  title: string;
  actions: string[];
};

/**
 * How the devtools UI reaches sources: the ones in this page (`local`), in
 * another window (`remote`), or saved in a capture file (`file`).
 */
export interface DevtoolsClient {
  kind: 'local' | 'remote' | 'file';
  sources(): Promise<DevtoolsSourceInfo[]>;
  /** Resolves `null` when the source has no snapshot. */
  snapshot(source: string): Promise<Json>;
  /** The source's buffered events, oldest first; with `afterSeq`, only newer ones. */
  events(
    source: string,
    opts?: { afterSeq?: number }
  ): Promise<DevtoolsEvent[]>;
  /**
   * Calls `listener` for each new event of the source. Returns the
   * unsubscribe. An event that a listener causes for its own source is
   * buffered but not announced: read it with `events`.
   */
  subscribe(
    source: string,
    listener: (event: DevtoolsEvent) => void
  ): () => void;
  /**
   * Rejects when the source or the action does not exist. A `remote` client
   * also rejects when the tab does not answer in 5 seconds, so an action that
   * reloads its tab returns first and reloads in a later task.
   */
  act(source: string, action: string, args?: Json): Promise<Json>;
}
