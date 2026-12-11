/** The account manager area's settings: state paths, route name and log stream. */

/** The owner of the area's runtime state (`state/run/account-manager`, never committed). */
export const owner = 'account-manager';

/**
 * Subdirectory under `state/run/account-manager` where runtimes before
 * delegation kept claimed tokens. The agent's process deletes it at startup.
 */
export const legacyTokensDirectory = 'tokens';

/** The log stream recording grant operations and proxy events: ids and outcomes only, never keys. */
export const logStream = 'account-manager';

/** The name the agent's process serves this area under (`/local/account-manager`). */
export const routeName = 'account-manager';

/** Header set on 401 answers when a managed account's grant was revoked or ended. */
export const revokedHeader = 'x-muppet-account-manager-revoked';

/** Header set on 401 answers when this agent has no active grant for the requested managed account. */
export const missingGrantHeader = 'x-muppet-account-manager-missing';

/**
 * Header set on 401 answers when the managed account's access expired (30 days
 * from approval, or a week unused). It works again once the person renews it.
 */
export const expiredHeader = 'x-muppet-account-manager-expired';

/** Header Macro sets on a 403 when a manager's grant lacks the scope a request needs: the scopes, any one of which would allow it. */
export const scopeRefusalHeader = 'x-macro-account-manager-scope';
