import { describe, expect, it } from 'vitest';
import {
  desktopPromptBottomInset,
  EMPTY_DESKTOP_PROMPT_REACH,
} from './desktop-prompt-reach';

describe('desktopPromptBottomInset', () => {
  const prompt = { bottom: 148, right: 400 };

  it('reserves bottom room plus gap across desktop viewports when a calendar reaches the bottom-right corner', () => {
    const viewports = [
      { width: 1280, height: 800 },
      { width: 1440, height: 900 },
      { width: 1600, height: 900 },
      { width: 1920, height: 1080 },
    ];

    for (const viewport of viewports) {
      const inset = desktopPromptBottomInset({
        container: { left: 56, right: viewport.width, bottom: viewport.height },
        viewport,
        prompt,
        gap: 12,
      });
      expect(inset).toBe(160);
      expect(viewport.height - inset).toBe(
        viewport.height - prompt.bottom - 12
      );
    }
  });

  it('returns zero when no desktop prompt is visible', () => {
    expect(
      desktopPromptBottomInset({
        container: { left: 56, right: 1600, bottom: 900 },
        viewport: { width: 1600, height: 900 },
        prompt: EMPTY_DESKTOP_PROMPT_REACH,
        gap: 12,
      })
    ).toBe(0);
  });

  it('leaves a left split pane alone when the prompt sits over the right pane', () => {
    expect(
      desktopPromptBottomInset({
        container: { left: 56, right: 828, bottom: 900 },
        viewport: { width: 1600, height: 900 },
        prompt,
        gap: 12,
      })
    ).toBe(0);
  });

  it('reserves room for a right split pane that overlaps the prompt horizontally', () => {
    expect(
      desktopPromptBottomInset({
        container: { left: 828, right: 1600, bottom: 900 },
        viewport: { width: 1600, height: 900 },
        prompt,
        gap: 12,
      })
    ).toBe(160);
  });

  it('returns zero when the container already ends above the prompt and gap', () => {
    expect(
      desktopPromptBottomInset({
        container: { left: 828, right: 1600, bottom: 600 },
        viewport: { width: 1600, height: 900 },
        prompt,
        gap: 12,
      })
    ).toBe(0);
  });

  it('accounts for a container that partially overlaps the prompt clearance band', () => {
    // promptTop = 900 - 148 = 752; with gap 12 the safe line is 740.
    // A container ending at 800 only needs 60px of bottom clearance.
    expect(
      desktopPromptBottomInset({
        container: { left: 56, right: 1600, bottom: 800 },
        viewport: { width: 1600, height: 900 },
        prompt,
        gap: 12,
      })
    ).toBe(60);
  });
});
