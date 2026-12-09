import { z } from 'zod';

export const THEME_SOURCE = 'theme';

const colorMode = z.enum(['light', 'dark']);

/** What `setMode` takes: one fixed mode, or `system` to follow the device. */
export const themeModeSchema = z.enum(['light', 'dark', 'system']);

/** The `theme` source's snapshot. The tab parses it: it can come from a capture file. */
export const themeSnapshotSchema = z.object({
  mode: themeModeSchema,
  /** The device's color scheme, which decides in `system` mode. */
  system: colorMode,
  /** The id of the theme on screen. No listed theme has it while the colors are unsaved edits. */
  current: z.string(),
  /** The id of the theme that light mode shows. */
  light: z.string(),
  /** The id of the theme that dark mode shows. */
  dark: z.string(),
  /** Every theme the app offers: the built-in ones, then the user's own. */
  themes: z.array(
    z.object({ id: z.string(), name: z.string(), mode: colorMode })
  ),
});

export type ThemeSnapshot = z.infer<typeof themeSnapshotSchema>;
