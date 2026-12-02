import type { Component } from 'solid-js';

/**
 * An item's own card in its share dialog, beside who it is shared with (a
 * tab of the share drawer on touch): an artifact's team gallery switch, or
 * the artifacts sharing reads of a database. The host owns its content.
 */
export type ShareAccessTab = {
  /** The tab's or card's title. */
  label: string;
  /** What it shows. */
  content: Component;
};
