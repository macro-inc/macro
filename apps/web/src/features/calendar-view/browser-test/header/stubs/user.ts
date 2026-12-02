export * from '../../../../../lib/core/context/user';

export function useUserId() {
  return () => 'macro|person@example.com';
}
