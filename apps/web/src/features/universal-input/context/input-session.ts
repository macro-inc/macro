import type { JSX } from 'solid-js';
import type { Draft } from '../core/input';
import type { InputLayout } from './capabilities';

/** What a change in the draft's editor did, besides its new text. */
export type DraftEdit = {
  /** The edit replaced a selection that held all of the text. */
  replacedAll: boolean;
  /** The text reads the same: the edit changed only its formatting. */
  sameWords: boolean;
  /** An input method is still composing, so the text can be its placeholder. */
  composing: boolean;
};

/** The host owns its text, input placement and navigation lifecycle. */
export interface InputSession {
  text: string;
  layout: InputLayout;
  selection?: { start: number; end: number };
  /** A draft the host kept from an earlier session, for this `text`. */
  draft?: Draft;
  /** The draft as it changes, for a host that keeps it past this session. */
  onDraftChange?(draft: Draft): void;
  /** Supply null when the host keeps its own editor mounted outside the form. */
  editor?: JSX.Element;
  /** `composing`: an input method is composing, so the text can be its placeholder. */
  onTextChange(text: string, edit?: { composing: boolean }): void;
  onSendingChange?(sending: boolean): void;
  /**
   * Gives the host the editor's Escape, which closes the editor's open menu
   * (format bar, link menu, mention search) and says whether one closed.
   */
  registerEscape?(
    closeMenu: ((event: KeyboardEvent) => boolean) | undefined
  ): void;
  /** `takesKeyboard`: what the result opens takes the keyboard from the host. */
  onComplete(result?: { takesKeyboard?: boolean }): void;
  onNavigate(): void;
}
