import { createUserScopedStorage } from '@core/util/userScopedStorage';
import {
  DEFAULT_HIGHLIGHT_COLOR,
  HIGHLIGHT_COLOR_TOKENS,
  type HighlightColorToken,
} from '@macro-inc/lexical-core/textStyle';
import { type Accessor, createSignal } from 'solid-js';
import { z } from 'zod';

const LAST_HIGHLIGHT_STORAGE = createUserScopedStorage(
  'markdown:last-highlight'
);
const LAST_HIGHLIGHT_SCHEMA = z.enum(HIGHLIGHT_COLOR_TOKENS);

/**
 * The last highlight color an account picked, which Shift Mod H repeats. It
 * is read from storage on each use, so every open document shares it; a pick
 * storage refused stays with this editor.
 */
export function createLastHighlight(userId: Accessor<string | undefined>) {
  const [unsaved, setUnsaved] = createSignal<{
    userId: string;
    token: HighlightColorToken;
  }>();
  const lastHighlight = (): HighlightColorToken => {
    const id = userId();
    if (!id) return DEFAULT_HIGHLIGHT_COLOR;
    const pending = unsaved();
    if (pending?.userId === id) return pending.token;
    const parsed = LAST_HIGHLIGHT_SCHEMA.safeParse(
      LAST_HIGHLIGHT_STORAGE.read(id)
    );
    return parsed.success ? parsed.data : DEFAULT_HIGHLIGHT_COLOR;
  };
  const setLastHighlight = (token: HighlightColorToken) => {
    const id = userId();
    if (!id) return;
    LAST_HIGHLIGHT_STORAGE.write(id, token);
    const saved = LAST_HIGHLIGHT_STORAGE.read(id) === token;
    setUnsaved(saved ? undefined : { userId: id, token });
  };
  return { lastHighlight, setLastHighlight };
}
