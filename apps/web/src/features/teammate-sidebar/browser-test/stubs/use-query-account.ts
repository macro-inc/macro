// The viewer's query account, without a sign-in.
import { ME } from './data';

export function useQueryAccount() {
  return () => ({ userId: ME, session: 'session-1' });
}
