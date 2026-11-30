import { type Accessor, createSignal, onCleanup } from 'solid-js';

/**
 * The secret a signing link ends in, read from an address's fragment. On the
 * web the fragment is the secret (`#<secret>`). The desktop and mobile apps
 * route by fragment, so there the route comes first and the secret after it
 * (`#/sign#<secret>`): the secret is what follows the last `#`. A fragment
 * that ends in a route (`#/sign`) or in nothing carries no secret.
 */
export function linkSecretOf(fragment: string): string {
  const last = fragment.slice(fragment.lastIndexOf('#') + 1);
  return last.startsWith('/') ? '' : last;
}

/**
 * The secret of the signing link this window was opened with, following the
 * address as its fragment changes. For a host without the app's router; a
 * routed page reads the router's own location, which is ahead of the
 * window's during a navigation. Create it under a Solid owner.
 */
export function createLinkSecret(): Accessor<string> {
  const read = () => linkSecretOf(window.location.hash);
  const [secret, setSecret] = createSignal(read());
  const follow = () => setSecret(read());
  window.addEventListener('hashchange', follow);
  onCleanup(() => window.removeEventListener('hashchange', follow));
  return secret;
}
