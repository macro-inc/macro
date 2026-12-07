export * from '../../../../lib/queries/auth/account-scope';

export function isCurrentQueryAccount(account: unknown) {
  return !!account;
}
