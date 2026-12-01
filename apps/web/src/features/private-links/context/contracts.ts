import type { Accessor } from 'solid-js';

/** What the server said about a private link for the signed-in viewer. */
export type PrivateLinkResolution =
  | { status: 'pending' }
  | { status: 'resolved'; path: string }
  /** An unknown token or no access; the two are one answer on purpose. */
  | { status: 'not-found' }
  | { status: 'failed' };

/** What the private link opener needs from the app. */
export type PrivateLinkOpenerSources = {
  /** Undefined while sign-in is still being confirmed. */
  authenticated: Accessor<boolean | undefined>;
  /** The signed-in account's email, to say who has no access. */
  email: Accessor<string | undefined>;
  /**
   * The server's answer. The adapter asks only once `authenticated` is true,
   * so a signed-out visit never resolves the token.
   */
  resolution: Accessor<PrivateLinkResolution>;
  retry: () => void;
  /**
   * Shows the in-app path in place of the link. False when the path is not
   * one a link may open (a call join, settings, sign-in), which shows as no
   * access.
   */
  open: (path: string) => boolean;
  /** Signs in, returning to this link after. */
  signIn: () => void;
};
