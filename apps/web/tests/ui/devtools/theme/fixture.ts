import type { ThemeSnapshot } from '../../../../src/features/devtools/core/theme';
import type { DevtoolsFixture } from '../fake-client';

type Chosen = Pick<ThemeSnapshot, 'mode' | 'light' | 'dark'>;

const THEMES: ThemeSnapshot['themes'] = [
  { id: 'Fixture Dark', name: 'Fixture Dark', mode: 'dark' },
  { id: 'Fixture Night', name: 'Fixture Night', mode: 'dark' },
  { id: 'Fixture Light', name: 'Fixture Light', mode: 'light' },
  { id: 'user-theme-1', name: 'My paper', mode: 'light' },
];

// What the fake page's user chose. The device's color scheme is the browser's.
let chosen: Chosen = {
  mode: 'system',
  light: 'Fixture Light',
  dark: 'Fixture Dark',
};

/** The `theme` source of a page that follows the device. */
export default {
  id: 'theme',
  title: 'Theme',
  get snapshot(): ThemeSnapshot {
    const system = window.matchMedia('(prefers-color-scheme: dark)').matches
      ? 'dark'
      : 'light';
    const shown = chosen.mode === 'system' ? system : chosen.mode;
    return { ...chosen, system, current: chosen[shown], themes: THEMES };
  },
  actions: {
    setMode(args) {
      chosen = { ...chosen, mode: args as Chosen['mode'] };
      return null;
    },
    setTheme(args) {
      const theme = THEMES.find((listed) => listed.id === args);
      if (!theme) throw new Error(`the fixture has no theme "${args}"`);
      chosen = { ...chosen, mode: theme.mode, [theme.mode]: theme.id };
      return null;
    },
  },
} satisfies DevtoolsFixture;
