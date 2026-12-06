import type { HotkeyToken } from '@core/hotkey/tokens';
import type { KlassConstructor, LexicalEditor, LexicalNode } from 'lexical';
import type { Component } from 'solid-js';

export type ActionContext = {
  sourceDocumentId?: string;
  sourceBlockName?: string;
  disableMentionTracking?: boolean;
};

/** The slash menu's sections, in the order the menu lists them. */
export enum ActionCategory {
  TEXT = 'text',
  LISTS = 'lists',
  MEDIA = 'media',
  MACRO = 'macro',
  DATA = 'data',
}

export const ACTION_CATEGORY_ORDER: readonly ActionCategory[] = [
  ActionCategory.TEXT,
  ActionCategory.LISTS,
  ActionCategory.MEDIA,
  ActionCategory.MACRO,
  ActionCategory.DATA,
];

export type Action = {
  id: string;
  /** The label the menu shows; a getter so it follows the interface language. */
  readonly name: string;
  keywords: string[];
  icon: Component<{ class?: string }>;
  category: ActionCategory;
  action: (editor: LexicalEditor, context?: ActionContext) => void;
  /** The Markdown a line starts with to make this block, e.g. `##`. */
  shortcut?: string;
  /** The keymap entry that runs this command; the menu shows its keys. */
  hotkey?: HotkeyToken;
  dependencies?: Array<KlassConstructor<typeof LexicalNode>>;
};
