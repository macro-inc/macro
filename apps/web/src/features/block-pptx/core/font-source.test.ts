import { describe, expect, it } from 'vitest';
import { currentOption, fontSections } from './font-source';

const THEME = { major: 'Calibri Light', minor: 'Calibri' };

describe('fontSections', () => {
  it('lists theme, deck, recent and all fonts, a font in several sections under distinct keys', () => {
    const sections = fontSections({
      query: '',
      theme: THEME,
      inDeck: [{ family: 'Georgia', status: 'embedded' }],
      recent: [{ family: 'Arial', status: 'available' }],
      results: [
        { family: 'Arial', status: 'available' },
        { family: 'Georgia', status: 'substituted', substitute: 'Gelasio' },
      ],
    });
    expect(sections).toEqual([
      {
        id: 'theme',
        options: [
          {
            key: 'theme:heading',
            value: '+mj-lt',
            family: 'Calibri Light',
            role: 'Headings',
            status: 'available',
          },
          {
            key: 'theme:body',
            value: '+mn-lt',
            family: 'Calibri',
            role: 'Body',
            status: 'available',
          },
        ],
      },
      {
        id: 'deck',
        options: [
          {
            key: 'deck:Georgia',
            value: 'Georgia',
            family: 'Georgia',
            status: 'embedded',
            substitute: undefined,
          },
        ],
      },
      {
        id: 'recent',
        options: [
          {
            key: 'recent:Arial',
            value: 'Arial',
            family: 'Arial',
            status: 'available',
            substitute: undefined,
          },
        ],
      },
      {
        id: 'all',
        options: [
          {
            key: 'all:Arial',
            value: 'Arial',
            family: 'Arial',
            status: 'available',
            substitute: undefined,
          },
          {
            key: 'all:Georgia',
            value: 'Georgia',
            family: 'Georgia',
            status: 'substituted',
            substitute: 'Gelasio',
          },
        ],
      },
    ]);
  });

  it('filters every section by the query and drops the empty ones', () => {
    const sections = fontSections({
      query: 'cal',
      theme: THEME,
      inDeck: [{ family: 'Georgia', status: 'available' }],
      recent: [{ family: 'Arial', status: 'available' }],
      results: [{ family: 'Calibri', status: 'available' }],
    });
    expect(sections.map((s) => [s.id, s.options.map((o) => o.key)])).toEqual([
      ['theme', ['theme:heading', 'theme:body']],
      ['all', ['all:Calibri']],
    ]);
  });

  it('keeps a font the source does not know listed when it is in use', () => {
    const sections = fontSections({
      query: '',
      inDeck: [],
      recent: [],
      results: [{ family: 'Arial', status: 'available' }],
      current: 'Futura PT',
    });
    expect(sections[0].options.map((o) => o.family)).toEqual([
      'Futura PT',
      'Arial',
    ]);
    expect(currentOption(sections, 'Futura PT')?.key).toBe('all:Futura PT');
  });

  it('resolves the selection to its first listing, and a theme reference to its theme row', () => {
    const sections = fontSections({
      query: '',
      theme: THEME,
      inDeck: [],
      recent: [{ family: 'Arial', status: 'available' }],
      results: [{ family: 'Arial', status: 'available' }],
    });
    expect(currentOption(sections, 'Arial')?.key).toBe('recent:Arial');
    expect(currentOption(sections, '+mn-lt')?.key).toBe('theme:body');
    expect(currentOption(sections, undefined)).toBeNull();
  });
});
