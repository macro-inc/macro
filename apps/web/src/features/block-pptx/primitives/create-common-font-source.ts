/**
 * The font source until the shared catalog lands (MACRO-7992): the common
 * Office fonts, every one available (the engine substitutes metric-compatible
 * faces), and the fonts picked recently. It knows nothing of the deck's own
 * fonts yet.
 */

import type { Accessor } from 'solid-js';
import {
  COMMON_FONTS,
  type FontEntry,
  type PptxFontSource,
} from '../core/font-source';

const available = (family: string): FontEntry => ({
  family,
  status: 'available',
});

export function createCommonFontSource(
  recentFamilies: Accessor<string[]>
): PptxFontSource {
  const none: FontEntry[] = [];
  return {
    inDeck: () => () => none,
    recent: () => () => recentFamilies().map(available),
    search: (query) => {
      const q = query.trim().toLowerCase();
      return COMMON_FONTS.filter((f) => f.toLowerCase().includes(q)).map(
        available
      );
    },
    ensure: async () => {},
  };
}
