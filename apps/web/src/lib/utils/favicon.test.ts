import FaviconSvg from '@icon/macro-logo.svg?raw';
import FaviconBadgeSvg from '@icon/macro-logo-badge.svg?raw';
import { describe, expect, it } from 'vitest';
import { withPixelSize } from './favicon';

function rootTag(svg: string): string {
  return svg.match(/<svg\b[^>]*>/)![0];
}

describe('withPixelSize', () => {
  it.each([
    ['logo', FaviconSvg],
    ['badge logo', FaviconBadgeSvg],
  ])('gives the %s root svg a square pixel size', (_, svg) => {
    const tag = rootTag(withPixelSize(svg, 48));
    expect(tag).toContain(' width="48"');
    expect(tag).toContain(' height="48"');
    expect(tag).not.toContain('100%');
  });

  it('leaves elements below the root alone', () => {
    const sized = withPixelSize(FaviconBadgeSvg, 48);
    expect(sized).toContain('<rect width="100%" height="100%"');
  });
});
