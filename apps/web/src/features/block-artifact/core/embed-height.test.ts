import { describe, expect, it } from 'vitest';
import {
  EMBED_DEFAULT_HEIGHT,
  EMBED_MAX_HEIGHT,
  EMBED_MIN_HEIGHT,
  fitEmbedHeight,
  isResizedByHand,
} from './embed-height';

describe('embed height', () => {
  it('takes the default height until the page reports its content', () => {
    expect(fitEmbedHeight(undefined)).toBe(EMBED_DEFAULT_HEIGHT);
    expect(fitEmbedHeight(Number.NaN)).toBe(EMBED_DEFAULT_HEIGHT);
  });

  it('fits the content, rounded up to whole pixels', () => {
    expect(fitEmbedHeight(212.3)).toBe(213);
  });

  it('keeps a tiny or empty page visible and a long one bounded', () => {
    expect(fitEmbedHeight(0)).toBe(EMBED_MIN_HEIGHT);
    expect(fitEmbedHeight(50_000)).toBe(EMBED_MAX_HEIGHT);
    expect(fitEmbedHeight(Number.POSITIVE_INFINITY)).toBe(EMBED_DEFAULT_HEIGHT);
  });

  it('treats a saved pixel height as resized by hand', () => {
    expect(isResizedByHand(480)).toBe(true);
    expect(isResizedByHand('400px')).toBe(false);
    expect(isResizedByHand('100%')).toBe(false);
  });
});
