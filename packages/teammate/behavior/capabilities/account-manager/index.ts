/**
 * Account manager: requesting, inspecting, approving/claiming, using, and
 * revoking delegated access to a person's Macro account. Claimed tokens live
 * only in the agent's running process and are never returned to scripts or the
 * model; `managedMacro` returns a Macro SDK client that proxies calls through
 * that process.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Macro } from '@macro-inc/sdk';
import { fill } from '../../prompt/fill.ts';
import type { AccountManagerContext } from './context.ts';
import docs from './prompt.md' with { type: 'text' };
import {
  checkPerson,
  checkTarget,
  type GrantStatus,
  type GrantTarget,
  type ManagedAccountGrant,
  type ManagedAccountSummary,
  type RevokedGrant,
} from './wire.ts';

export type { AccountManagerPorts } from './bridge.ts';
export type {
  GrantStatus,
  GrantTarget,
  ManagedAccountGrant,
  ManagedAccountSummary,
  RevokedGrant,
};

type Needs = Pick<AccountManagerContext, 'accountManager'>;

/**
 * Asks `person` (a Macro user id, `macro|...`, e.g. `context.config.owner`) to
 * let you manage their Macro account. Macro posts an approval card in your DM
 * with them. Returns the grant's current status (`pending`, `approved`, or
 * `active` with `ready`); never returns a token. Once they approve, call
 * `claimAccountAccess` to claim and store the token.
 */
export const requestAccountAccess = async (
  needs: Needs,
  { person }: { readonly person: string }
): Promise<ManagedAccountGrant> =>
  needs.accountManager.request(checkPerson(person));

/**
 * Inspects the newest account-manager grant with `person` (`macro|...`), or
 * one specific grant by `grantId` (from an `<m-account-manager-request>` DM
 * card). Returns `null` when no grant exists. `ready: true` means you hold the
 * claimed token and can call `managedMacro`.
 */
export const accountAccessStatus = async (
  needs: Needs,
  target: GrantTarget
): Promise<ManagedAccountGrant | null> =>
  needs.accountManager.status(checkTarget(target));

/**
 * Lists the Macro accounts you currently hold a claimed account-manager token
 * for (`person`, `grantId`, `claimedAt`), never the tokens themselves.
 */
export const listManagedAccounts = async (
  needs: Needs
): Promise<readonly ManagedAccountSummary[]> => needs.accountManager.list();

/**
 * Approves a person-initiated request (`requestedBy: 'managed'`, from their
 * Access tab or an `<m-account-manager-request>` DM card) and claims the
 * one-time token in one step, storing it privately in your running process.
 * Returns the active grant with `ready: true`, never the token.
 */
export const approveAccountAccess = async (
  needs: Needs,
  target: GrantTarget
): Promise<ManagedAccountGrant> =>
  needs.accountManager.approve(checkTarget(target));

/**
 * Claims the one-time token for a grant the person approved (`status:
 * 'approved'`), storing it privately in your running process. Idempotent when
 * you already claimed and stored that grant's token. Returns the active grant
 * with `ready: true`, never the token.
 */
export const claimAccountAccess = async (
  needs: Needs,
  target: GrantTarget
): Promise<ManagedAccountGrant> =>
  needs.accountManager.claim(checkTarget(target));

/**
 * Declines a pending person-initiated account-manager request (`requestedBy:
 * 'managed'`). Returns the declined grant.
 */
export const declineAccountAccess = async (
  needs: Needs,
  target: GrantTarget
): Promise<ManagedAccountGrant> =>
  needs.accountManager.decline(checkTarget(target));

/**
 * Revokes an account-manager grant (or withdraws your open request) and drops
 * any locally stored token for it. Safe to repeat if already revoked.
 */
export const revokeAccountAccess = async (
  needs: Needs,
  target: GrantTarget
): Promise<RevokedGrant> => needs.accountManager.revoke(checkTarget(target));

/**
 * Returns a Macro SDK client (`Macro`) that acts in `person`'s Macro account
 * (`macro|...`). Your running process holds and attaches the claimed token on
 * each request; your script never sees it. If access was revoked (HTTP 401),
 * the stored token is dropped automatically and the call throws a clear error.
 * If access expired (HTTP 401 saying so), the token is kept: ask the person to
 * renew it in Macro, and it works again.
 * Always tell people plainly whose Macro account you acted in.
 */
export const managedMacro = async (
  needs: Needs,
  { person }: { readonly person: string }
): Promise<Macro> => needs.accountManager.macroFor(checkPerson(person));

export const accountManagerModule = module({
  name: 'accountManager',
  summary:
    "Request, inspect, approve/claim, use (`managedMacro`), and revoke delegated access to a person's Macro account without ever seeing the token.",
  docs: fill(docs),
  file: import.meta.path,
  functions: {
    requestAccountAccess,
    accountAccessStatus,
    listManagedAccounts,
    approveAccountAccess,
    claimAccountAccess,
    declineAccountAccess,
    revokeAccountAccess,
    managedMacro,
  },
});

export const accountManagerCapabilities =
  behavior<Needs>().capability(accountManagerModule);
