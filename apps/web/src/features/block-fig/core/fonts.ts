/**
 * Matching the fonts on this computer to a Figma family and style.
 */

import { parseStyle } from './type';

/** A font on this computer, as the Local Font Access API lists it. */
export interface LocalFont {
  family: string;
  style: string;
  fullName: string;
  postscriptName: string;
}

const squash = (s: string) => s.toLowerCase().replace(/[\s_-]/g, '');

/**
 * The local fonts of a Figma family, best match for `style` first: the
 * same style name, else the same weight and slant.
 */
export function localFontsFor<T extends LocalFont>(
  fonts: T[],
  family: string,
  style: string
): T[] {
  const name = squash(family);
  const own = fonts.filter((f) => squash(f.family) === name);
  const want = parseStyle(style);
  const score = (f: T) => {
    if (squash(f.style) === squash(style)) return 0;
    const got = parseStyle(f.style);
    return (
      Math.abs(got.weight - want.weight) +
      (got.italic === want.italic ? 0 : 1000)
    );
  };
  return [...own].sort((a, b) => score(a) - score(b));
}
