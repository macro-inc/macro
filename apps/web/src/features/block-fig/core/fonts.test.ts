import { describe, expect, it } from 'vitest';
import { localFontsFor } from './fonts';

describe('local fonts', () => {
  const font = (family: string, style: string) => ({
    family,
    style,
    fullName: `${family} ${style}`,
    postscriptName: `${family}-${style}`.replace(/ /g, ''),
  });
  const fonts = [
    font('Helvetica Neue', 'Bold'),
    font('Helvetica Neue', 'Regular'),
    font('Helvetica Neue', 'Light Italic'),
    font('Helvetica', 'Regular'),
  ];

  it('finds a family, the asked style first', () => {
    const styles = (style: string) =>
      localFontsFor(fonts, 'helvetica neue', style).map((f) => f.style);
    expect(styles('Regular')).toEqual(['Regular', 'Bold', 'Light Italic']);
    expect(styles('Light Italic')[0]).toBe('Light Italic');
    expect(styles('Semi Bold')[0]).toBe('Bold');
    expect(localFontsFor(fonts, 'Arial', 'Regular')).toEqual([]);
  });
});
