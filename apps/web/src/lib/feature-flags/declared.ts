import declared from '../../../../../feature-flags.json';

/**
 * A key declared in the repository's `feature-flags.json`: every PostHog key
 * the web app or a service reads. Every flag read takes one (`defineFlag`,
 * `FeatureFlagSource.read`), so reading any other string is a type error, not
 * a runtime check. The type alone bundles nothing.
 */
export type FlagKey = keyof typeof declared;

type Declaration = { description: string; default: boolean; dev?: boolean };

/**
 * The value a deployed development-mode build reads for `key` instead of
 * asking PostHog (the file's `dev`), or `undefined` when the flag has none.
 *
 * Only development-mode builds call this, so a production bundle has none of
 * the file. In app builds the `featureFlagDevValues` Vite plugin
 * (`vite.base.ts`) trims the file to the `dev` values (no descriptions or
 * defaults), so a development bundle carries `{key: {dev}}` for the flags
 * that declare one.
 */
export function declaredDevValue(key: string): boolean | undefined {
  const declarations: Record<string, Declaration> = declared;
  return Object.hasOwn(declarations, key) ? declarations[key].dev : undefined;
}
