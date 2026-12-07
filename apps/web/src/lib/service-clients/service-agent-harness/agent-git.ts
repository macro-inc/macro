import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';

/**
 * A clone URL for an agent teammate's repo, carrying a token that reads that
 * repo once, until `expiresAt`. The URL is a credential: never log it.
 */
export type CloneToken = {
  cloneUrl: string;
  /** RFC 3339, by the server's clock. */
  expiresAt: string;
  /** The same as seconds from the answer, whatever the client's clock says. */
  expiresInSeconds: number;
};

/**
 * The agent teammates' repos (`crates/ai/teammates/agent_git`), served by the agent
 * harness under `/agent-git`.
 */
export const agentGitClient = {
  /**
   * Mint a clone token for the agent's repo. Only a team admin or owner gets
   * one; anyone else, like a missing repo, is NOT_FOUND.
   */
  createCloneToken: (agentUserId: string) =>
    fetchWithToken<CloneToken>(`${SERVER_HOSTS['agent-git']}/clone-tokens`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ agentUserId }),
    }),
};
