import { createContext, useContext } from 'solid-js';

/**
 * Present while threads open in a reading pane beside the list instead of
 * replacing it. The list keeps its own keys; the reader's live in a child
 * scope so the two never replace each other's registrations.
 */
export type EmailReaderPane = {
  /** The reader's hotkey scope, a child of the split's. */
  hotkeyScope: string;
  /** Hands the keyboard back to the list without closing the thread. */
  focusList: () => void;
};

export const EmailReaderPaneContext = createContext<EmailReaderPane>();

export const useEmailReaderPane = () => useContext(EmailReaderPaneContext);

/** Hooks the list uses while threads open in the reading pane beside it. */
export type EmailListPane = {
  /**
   * The reader has the keyboard. The list's keys stand down so a key the
   * reader does not use (Backspace, Cmd+A) never acts on the list.
   */
  readerHasKeyboard: () => boolean;
};
