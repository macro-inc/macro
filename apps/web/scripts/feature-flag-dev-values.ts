import { fileURLToPath } from 'node:url';
import { normalizePath, type Plugin } from 'vite';

const DECLARED = normalizePath(
  fileURLToPath(new URL('../../../feature-flags.json', import.meta.url))
);

type Declaration = { dev?: boolean };

/**
 * `feature-flags.json` as the app bundle sees it: only the `dev` values
 * (`{key: {dev}}` for the flags that declare one), which development-mode
 * builds read in place of PostHog, and nothing in a production build. Flag
 * keys are checked at compile time (`FlagKey`), so the bundle needs no list
 * of declared flags, descriptions or local defaults.
 */
export function featureFlagDevValues(mode: string): Plugin {
  return {
    name: 'feature-flag-dev-values',
    enforce: 'pre',
    transform(code, id) {
      if (normalizePath(id.split('?')[0]) !== DECLARED) return;
      const declared: Record<string, Declaration> =
        mode === 'production' ? {} : JSON.parse(code);
      const devValues = Object.fromEntries(
        Object.entries(declared)
          .filter(([, flag]) => flag.dev !== undefined)
          .map(([key, flag]) => [key, { dev: flag.dev }])
      );
      return { code: JSON.stringify(devValues), map: null };
    },
  };
}
