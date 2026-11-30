import { type Accessor, createSignal, onCleanup } from 'solid-js';

/** The secret a signing link ends in: the page address's fragment. */
function readSecret(): string {
  return window.location.hash.replace(/^#/, '');
}

/**
 * The secret of the signing link this page was opened with, following the
 * address as it changes. A link carries its secret as the fragment
 * (`/sign#<secret>`), which a browser sends to no server, so it is in no
 * access log or referrer. Create it under a Solid owner.
 */
export function createLinkSecret(): Accessor<string> {
  const [secret, setSecret] = createSignal(readSecret());
  const follow = () => setSecret(readSecret());
  window.addEventListener('hashchange', follow);
  onCleanup(() => window.removeEventListener('hashchange', follow));
  return secret;
}
