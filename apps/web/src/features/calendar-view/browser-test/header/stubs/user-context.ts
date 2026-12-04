export * from '../../../../../lib/core/context/user';

// No one is signed in: Search's people filters list no contacts and read none.
export function useIsAuthenticated() {
  return () => false;
}
export function useUserId() {
  return () => undefined;
}
