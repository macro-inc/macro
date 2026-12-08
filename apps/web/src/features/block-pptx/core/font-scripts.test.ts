import { describe, expect, it } from 'vitest';
import { scriptFamilies } from './font-scripts';

describe('fonts for scripts the bundled faces lack', () => {
  it('needs none for Latin, Greek, Cyrillic, Arabic and Hebrew', () => {
    expect(scriptFamilies('Revenue Ελληνικά Русский مرحبا שלום')).toEqual([]);
  });

  it('draws Japanese with the Japanese family, then Chinese for kanji it lacks', () => {
    expect(scriptFamilies('売上高は前年比 カタカナ')).toEqual([
      'Noto Sans JP',
      'Noto Sans SC',
    ]);
    expect(scriptFamilies('カタカナ')).toEqual(['Noto Sans JP']);
  });

  it('draws Han without kana as Simplified Chinese', () => {
    expect(scriptFamilies('年度预算报告')).toEqual(['Noto Sans SC']);
  });

  it('lists each script a deck mixes', () => {
    expect(scriptFamilies('연간 예산 งบประมาณ हिन्दी 预算')).toEqual([
      'Noto Sans SC',
      'Noto Sans KR',
      'Noto Sans Thai',
      'Noto Sans Devanagari',
    ]);
  });

  it('draws Odia, and Devanagari past its main block (Vedic marks)', () => {
    expect(scriptFamilies('ଓଡ଼ିଆ')).toEqual(['Noto Sans Oriya']);
    expect(scriptFamilies('\u{A8F2}\u{1CD0}')).toEqual([
      'Noto Sans Devanagari',
    ]);
  });
});
