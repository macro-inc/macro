import { devtoolsEvent, registerDevtoolsSource } from '@app/lib/devtools';
import {
  currentThemeId,
  darkModeTheme,
  lightModeTheme,
  setThemeMode,
  systemMode,
  themeMode,
  themes,
} from '@theme/signals/themeSignals';
import {
  applyTheme,
  pinTheme,
  resolveActiveThemeId,
} from '@theme/utils/themeUtils';
import { batch, createEffect, createRoot, on } from 'solid-js';
import { z } from 'zod';
import {
  THEME_SOURCE,
  type ThemeSnapshot,
  themeModeSchema,
} from '../core/theme';

const snapshot = (): ThemeSnapshot => ({
  mode: themeMode(),
  system: systemMode(),
  current: currentThemeId(),
  light: lightModeTheme(),
  dark: darkModeTheme(),
  themes: themes().map(({ id, name, mode }) => ({ id, name, mode })),
});

/**
 * The `theme` source: the app's own theme state, and actions that change it
 * as Settings > Appearance does. It reports `changed` whenever that state
 * changes, from here or from anywhere else in the app.
 */
export default function install(): () => void {
  const unregister = registerDevtoolsSource({
    id: THEME_SOURCE,
    title: 'Theme',
    snapshot,

    actions: {
      setMode(args) {
        const mode = themeModeSchema.parse(args);
        // One batch, so the change reports one event.
        batch(() => {
          setThemeMode(mode);
          applyTheme(resolveActiveThemeId());
        });
        return null;
      },

      /** Shows the theme with this id, and fixes the mode to the theme's own. */
      setTheme(args) {
        const id = z.string().parse(args);
        const theme = themes().find((listed) => listed.id === id);
        if (!theme) throw new Error(`The app has no theme "${id}".`);
        batch(() => {
          pinTheme(theme);
          applyTheme(resolveActiveThemeId());
        });
        return null;
      },
    },
  });

  // An installer runs after an `await`, so the effect needs its own root.
  const stopReporting = createRoot((dispose) => {
    createEffect(
      on(
        snapshot,
        ({ mode, system, current }) =>
          devtoolsEvent(THEME_SOURCE, 'changed', { mode, system, current }),
        { defer: true }
      )
    );
    return dispose;
  });

  return () => {
    stopReporting();
    unregister();
  };
}
