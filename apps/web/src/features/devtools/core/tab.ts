import type { DevtoolsClient } from '@app/lib/devtools';
import type { Component } from 'solid-js';

/**
 * One devtools tab. `tabs/<id>/definition.ts` default-exports one, and the
 * panel finds it by glob.
 */
export type DevtoolsTab = {
  /** The id of the source it shows. */
  id: string;
  title: string;
  /**
   * Place in the tab strip, lowest first: flags 10, logs 20, traces 25,
   * cache 30, wasm 40, native 50, capture 60, replay 70.
   */
  order: number;
  /** Also shown in the phone sheet. */
  phone?: boolean;
  /** Hides the tab when false, such as outside Tauri. */
  available?: () => boolean;
  /** Made with `lazy()` from `@core/util/lazy`, so each tab is its own chunk. */
  component: Component<{ client: DevtoolsClient }>;
  /**
   * Shown beside the title in the tab strip, whichever tab is open: the
   * capture tab's recording dot. It says what the page does now, so it gets
   * the live client, also while a capture file is open. Not lazy: it mounts
   * with the panel.
   */
  mark?: Component<{ client: DevtoolsClient }>;
};
