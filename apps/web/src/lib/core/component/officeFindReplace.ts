export type FindReplaceKeyEvent = Pick<
  KeyboardEvent,
  'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'isComposing'
> & {
  /** Legacy key code used by Safari/WKWebView (`229`) during IME composition. */
  keyCode?: number;
};

export type FindReplaceKeyField = 'find' | 'replace' | 'bar';

export type FindReplaceKeyAction =
  | 'close'
  | 'next'
  | 'prev'
  | 'replace'
  | 'focus-find';

/** Whether a keyboard event is the platform find shortcut (Cmd/Ctrl+F). */
export function isFindShortcut(event: FindReplaceKeyEvent): boolean {
  return (
    (event.metaKey || event.ctrlKey) && !event.altKey && event.code === 'KeyF'
  );
}

/**
 * Resolves a keyboard event inside an office find/replace bar into a semantic
 * action, guarding IME composition (including Safari/WKWebView `keyCode === 229`)
 * and handling Escape, Enter, Mod+F, and Mod+G.
 */
export function resolveOfficeFindReplaceKey(
  event: FindReplaceKeyEvent,
  field: FindReplaceKeyField
): FindReplaceKeyAction | undefined {
  if (event.isComposing || event.keyCode === 229) return undefined;

  if (event.key === 'Escape') return 'close';

  if (isFindShortcut(event)) return 'focus-find';

  if (
    (event.metaKey || event.ctrlKey) &&
    !event.altKey &&
    event.code === 'KeyG'
  ) {
    return event.shiftKey ? 'prev' : 'next';
  }

  if (event.key === 'Enter') {
    if (field === 'find') return event.shiftKey ? 'prev' : 'next';
    if (field === 'replace') return 'replace';
  }

  return undefined;
}
