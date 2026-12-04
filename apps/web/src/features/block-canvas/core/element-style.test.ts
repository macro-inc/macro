import { describe, expect, it } from 'vitest';
import {
  colorToHex,
  firstFontFamily,
  fontFamilyValue,
  lineHeightRatio,
  pixels,
  sizeMode,
  sizeValue,
  sourceColors,
  stylesheetFontFamilies,
  uniformSides,
} from './element-style';

describe('element styles', () => {
  it('reads lengths', () => {
    expect(pixels('64px')).toBe(64);
    expect(pixels('12.345px')).toBe(12.35);
    expect(pixels('auto')).toBeUndefined();
  });

  it('writes computed colours as hex', () => {
    expect(colorToHex('rgb(255, 0, 16)')).toBe('#ff0010');
    expect(colorToHex('rgba(0, 0, 0, 0.5)')).toBe('#00000080');
    expect(colorToHex('rgb(0 0 0 / 50%)')).toBe('#00000080');
    expect(colorToHex('rgba(0, 0, 0, 0)')).toBe('transparent');
    expect(colorToHex('currentcolor')).toBe('currentcolor');
  });

  it('reads and writes font families', () => {
    expect(firstFontFamily('"Roboto Slab", serif')).toBe('Roboto Slab');
    expect(fontFamilyValue('Roboto Slab')).toBe('"Roboto Slab"');
    expect(fontFamilyValue('serif')).toBe('serif');
  });

  it('lists the families a stylesheet loads and names, once each', () => {
    expect(
      stylesheetFontFamilies(
        '@import url("https://fonts.googleapis.com/css2?family=Roboto+Slab:wght@400&family=Inter");\n' +
          'h1 { font-family: "Roboto Slab", serif } p { font-family: Lato; } code { font-family: monospace }'
      )
    ).toEqual(['Roboto Slab', 'Inter', 'Lato']);
  });

  it('keeps a family whose URL escape is malformed, as written', () => {
    expect(
      stylesheetFontFamilies(
        '@import url("https://fonts.googleapis.com/css2?family=Bad%E0%A4%A");'
      )
    ).toEqual(['Bad%E0%A4%A']);
  });

  it('collects the colours a source writes', () => {
    expect(sourceColors('a { color: #FFF; b: #123456; c: #fff }')).toEqual([
      '#fff',
      '#123456',
    ]);
  });

  it('maps sizes to the modes the panel offers and back', () => {
    expect(sizeMode(undefined)).toBe('auto');
    expect(sizeMode('fit-content')).toBe('hug');
    expect(sizeMode('100%')).toBe('fill');
    expect(sizeMode('240px')).toBe('fixed');
    expect(sizeValue('auto', 10)).toBeNull();
    expect(sizeValue('fixed', 240.4)).toBe('240px');
  });

  it('reads uniform sides and line heights', () => {
    const styles = {
      'padding-top': '8px',
      'padding-right': '8px',
      'padding-bottom': '8px',
      'padding-left': '8px',
      'margin-top': '0px',
      'margin-right': '4px',
      'margin-bottom': '0px',
      'margin-left': '0px',
      'font-size': '20px',
      'line-height': '30px',
    };
    expect(uniformSides(styles, 'padding')).toBe(8);
    expect(uniformSides(styles, 'margin')).toBeUndefined();
    expect(lineHeightRatio(styles)).toBe(1.5);
  });
});
