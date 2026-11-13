import type { EditorState } from 'lexical';
import { type Accessor, createContext, useContext } from 'solid-js';
import type { createTranslation } from '../primitives/create-translation';
import type { createMarkdownTranslationTarget } from '../primitives/markdown-target';

export type MarkdownTranslationContextValue = {
  source: ReturnType<typeof createMarkdownTranslationTarget>;
  setStateRef: (state: Accessor<EditorState | null> | undefined) => void;
  translation: ReturnType<typeof createTranslation>;
  surface: 'channel' | 'email';
};

const MarkdownTranslationContext =
  createContext<MarkdownTranslationContextValue>();

export const MarkdownTranslationProvider = MarkdownTranslationContext.Provider;
export const useMarkdownTranslation = () =>
  useContext(MarkdownTranslationContext);
