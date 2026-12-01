import { type Accessor, createEffect, createSignal, on } from 'solid-js';
import { match } from 'ts-pattern';
import type { PrivateLinkOpenerSources } from '../context/contracts';

export type PrivateLinkOpenerView =
  | { t: 'checking-sign-in' }
  | { t: 'signed-out' }
  | { t: 'resolving' }
  | { t: 'opening' }
  | { t: 'no-access' }
  | { t: 'failed' };

/**
 * Follows a private link: waits for sign-in, asks where it leads, then opens
 * that path in its place. A path the app won't open reads as no access, as
 * an unknown token and no access do, so the page never says which it was.
 */
export function createPrivateLinkOpener(
  sources: PrivateLinkOpenerSources
): Accessor<PrivateLinkOpenerView> {
  const [refusedPath, setRefusedPath] = createSignal<string>();

  const resolvedPath = () => {
    if (sources.authenticated() !== true) return undefined;
    const resolution = sources.resolution();
    return resolution.status === 'resolved' ? resolution.path : undefined;
  };

  // Navigation is the side effect this view exists for.
  createEffect(
    on(resolvedPath, (path) => {
      if (path === undefined) return;
      if (!sources.open(path)) setRefusedPath(path);
    })
  );

  return (): PrivateLinkOpenerView => {
    const authenticated = sources.authenticated();
    if (authenticated === undefined) return { t: 'checking-sign-in' };
    if (!authenticated) return { t: 'signed-out' };

    return match(sources.resolution())
      .returnType<PrivateLinkOpenerView>()
      .with({ status: 'pending' }, () => ({ t: 'resolving' }))
      .with({ status: 'not-found' }, () => ({ t: 'no-access' }))
      .with({ status: 'failed' }, () => ({ t: 'failed' }))
      .with({ status: 'resolved' }, ({ path }) =>
        refusedPath() === path ? { t: 'no-access' } : { t: 'opening' }
      )
      .exhaustive();
  };
}
