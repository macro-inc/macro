import { createSignal } from 'solid-js';
import {
  isCurrentQueryAccount,
  type QueryAccount,
} from '../auth/account-scope';

const [taskPolicyChange, setTaskPolicyChange] = createSignal<
  QueryAccount | undefined
>();

export { taskPolicyChange };

/** A settled settings write refreshes readers only in its original login session. */
export function publishTaskPolicyChange(
  account: QueryAccount | undefined
): void {
  if (isCurrentQueryAccount(account)) setTaskPolicyChange({ ...account });
}
