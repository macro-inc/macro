import type { Component } from 'solid-js';

/**
 * An item's own access summary in its share dialog, beside who it is
 * shared with: an artifact's Access tab. The host owns its content.
 */
export type ShareAccessTab = {
  /** The tab's or card's title. */
  label: string;
  /** What it shows. */
  content: Component;
  /** Open on this tab on phones, as when a pending item is reviewed. */
  initial?: boolean;
};
