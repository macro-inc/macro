import { createLocalClient, setDevtoolsActive } from '@app/lib/devtools';
import {
  currentThemeId,
  htmlColor,
  themeMode,
} from '@theme/signals/themeSignals';
import { afterEach, expect, it } from 'vitest';
import { THEME_SOURCE, themeSnapshotSchema } from '../core/theme';
import install from './theme';

afterEach(() => {
  setDevtoolsActive(false);
  localStorage.clear();
});

it('switches the app theme by mode and by theme, and reports each change once', async () => {
  setDevtoolsActive(true);
  const uninstall = install();
  const client = createLocalClient();
  const read = async () =>
    themeSnapshotSchema.parse(await client.snapshot(THEME_SOURCE));
  const lightOnScreen = () => document.documentElement.dataset.themeLight;

  await client.act(THEME_SOURCE, 'setMode', 'light');
  expect(themeMode()).toBe('light');
  expect(currentThemeId()).toBe('Macro Light');
  expect(lightOnScreen()).toBe('true');
  expect(await read()).toMatchObject({ mode: 'light', current: 'Macro Light' });
  // The color the next page load paints first is the new theme's too.
  const lightFirstPaint = htmlColor().color;

  // A dark theme picked in light mode must show: the mode follows the theme.
  await client.act(THEME_SOURCE, 'setTheme', 'Void');
  expect(lightOnScreen()).toBe('false');
  expect(htmlColor().color).not.toBe(lightFirstPaint);
  expect(await read()).toMatchObject({
    mode: 'dark',
    current: 'Void',
    dark: 'Void',
    light: 'Macro Light',
  });

  await client.act(THEME_SOURCE, 'setMode', 'system');
  expect((await read()).mode).toBe('system');

  await expect(client.act(THEME_SOURCE, 'setTheme', 'gone')).rejects.toThrow(
    'no theme "gone"'
  );
  await expect(client.act(THEME_SOURCE, 'setMode', 'sepia')).rejects.toThrow();
  expect((await read()).mode).toBe('system');

  const reported = await client.events(THEME_SOURCE);
  expect(reported.map((event) => [event.name, event.data])).toEqual([
    ['changed', { mode: 'light', system: 'light', current: 'Macro Light' }],
    ['changed', { mode: 'dark', system: 'light', current: 'Void' }],
    ['changed', { mode: 'system', system: 'light', current: 'Macro Light' }],
  ]);

  uninstall();
  await client.act(THEME_SOURCE, 'setMode', 'dark').catch(() => undefined);
  expect(await client.events(THEME_SOURCE)).toHaveLength(3);
});
