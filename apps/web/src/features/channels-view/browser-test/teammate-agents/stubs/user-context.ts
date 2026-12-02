// The viewer, without a session: every query stays on its seed.
import { ME } from './data';

export * from '../../../../../lib/core/context/user';

export function useUserId() {
  return () => ME;
}

export function useIsAuthenticated() {
  return () => false;
}
