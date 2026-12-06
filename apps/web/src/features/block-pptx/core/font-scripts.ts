/**
 * Fonts for the scripts a deck's text uses that the engine's bundled faces
 * don't cover (it bundles Latin, Greek, Cyrillic, Arabic and Hebrew). The
 * engine draws a character no chosen face has with any registered face
 * that has it, so loading these, cut to the deck's characters, draws text
 * that would otherwise be empty boxes.
 */

/** A script by its characters, and the Google family that draws it. */
interface ScriptFont {
  matches: RegExp;
  family: string;
}

/**
 * Kana marks Japanese, whose family also covers the kanji in it. Han is
 * also given Simplified Chinese, for the characters Japanese fonts lack
 * (a deck can mix both); the engine tries faces in the order loaded.
 */
const SCRIPT_FONTS: ScriptFont[] = [
  { matches: /[぀-ヿㇰ-ㇿｦ-ﾟ]/, family: 'Noto Sans JP' },
  { matches: /[ᄀ-ᇿ㄰-㆏가-힯]/, family: 'Noto Sans KR' },
  { matches: /[฀-๿]/, family: 'Noto Sans Thai' },
  { matches: /[ऀ-ॿ꣠-ꣿ᳐-᳿]/, family: 'Noto Sans Devanagari' },
  { matches: /[ঀ-৿]/, family: 'Noto Sans Bengali' },
  { matches: /[਀-੿]/, family: 'Noto Sans Gurmukhi' },
  { matches: /[઀-૿]/, family: 'Noto Sans Gujarati' },
  { matches: /[଀-୿]/, family: 'Noto Sans Oriya' },
  { matches: /[஀-௿]/, family: 'Noto Sans Tamil' },
  { matches: /[ఀ-౿]/, family: 'Noto Sans Telugu' },
  { matches: /[ಀ-೿]/, family: 'Noto Sans Kannada' },
  { matches: /[ഀ-ൿ]/, family: 'Noto Sans Malayalam' },
  { matches: /[඀-෿]/, family: 'Noto Sans Sinhala' },
  { matches: /[຀-໿]/, family: 'Noto Sans Lao' },
  { matches: /[ក-៿]/, family: 'Noto Sans Khmer' },
  { matches: /[ሀ-፿]/, family: 'Noto Sans Ethiopic' },
  { matches: /[Ⴀ-ჿ]/, family: 'Noto Sans Georgian' },
  { matches: /[԰-֏]/, family: 'Noto Sans Armenian' },
];

const HAN = /[㐀-䶿一-鿿豈-﫿]/;
const KANA_FAMILY = 'Noto Sans JP';
const HAN_FAMILY = 'Noto Sans SC';

/** The families `text`'s scripts need beyond the bundled faces, in order. */
export function scriptFamilies(text: string): string[] {
  const families = SCRIPT_FONTS.filter((s) => s.matches.test(text)).map(
    (s) => s.family
  );
  if (!HAN.test(text)) return families;
  // After Japanese when there is kana, so its kanji keep Japanese forms.
  const at = families.includes(KANA_FAMILY) ? 1 : 0;
  return [...families.slice(0, at), HAN_FAMILY, ...families.slice(at)];
}
