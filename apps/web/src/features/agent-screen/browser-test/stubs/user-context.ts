import { ME } from './dm';

export * from '../../../../lib/core/context/user';

export function useUserId() {
  return () => ME;
}

/** Signed in, as the DM's viewer; the team query that reads it stays off. */
export function useIsAuthenticated() {
  return () => true;
}
