import { openExternalUrl } from '@core/util/url';
import { usePreference } from './use-preference';

export type GithubPullRequestOpenTarget = 'macro' | 'github';

const STORAGE_KEY = 'macro:pref:github:pull-request-open-target';

/**
 * Normalize a saved or selected value so corrupted storage always falls back to
 * Macro's default in-app pull request view.
 */
export function parseGithubPullRequestOpenTarget(
  value: unknown
): GithubPullRequestOpenTarget {
  return value === 'github' ? 'github' : 'macro';
}

/**
 * Where clicking a GitHub pull request opens, chosen in Settings → Integrations
 * → GitHub. Defaults to opening Macro's native PR view; when set to `'github'`,
 * clicks open the pull request directly on github.com.
 */
const [
  storedGithubPullRequestOpenTarget,
  setStoredGithubPullRequestOpenTarget,
] = usePreference<GithubPullRequestOpenTarget>(STORAGE_KEY, {
  default: 'macro',
  syncTabs: true,
});

export const githubPullRequestOpenTarget = (): GithubPullRequestOpenTarget =>
  parseGithubPullRequestOpenTarget(storedGithubPullRequestOpenTarget());

export const openGithubPullRequestsOnGithub = (): boolean =>
  githubPullRequestOpenTarget() === 'github';

export function setGithubPullRequestOpenTarget(
  target: GithubPullRequestOpenTarget
) {
  setStoredGithubPullRequestOpenTarget(
    parseGithubPullRequestOpenTarget(target)
  );
}

/**
 * Validate a GitHub URL safe to open directly when the user prefers GitHub.
 * Requires `https://github.com/...` (or `www.github.com`) with a non-empty path
 * and no embedded credentials.
 */
export function githubExternalUrl(
  url: string | null | undefined
): string | undefined {
  if (!url) return undefined;
  const trimmed = url.trim();
  if (!trimmed) return undefined;
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== 'https:') return undefined;
    if (parsed.port) return undefined;
    if (parsed.username || parsed.password) return undefined;
    const host = parsed.hostname.toLowerCase();
    if (host !== 'github.com' && host !== 'www.github.com') return undefined;
    if (parsed.pathname === '/' || parsed.pathname.length < 2) return undefined;
    return parsed.href;
  } catch {
    return undefined;
  }
}

/**
 * If the user chose "Open on GitHub" and a valid `https://github.com/...` URL
 * is available, open it via Macro's standard external-link opener and return
 * `true`. Otherwise return `false` so the caller opens Macro's native entity.
 */
export function tryOpenGithubPullRequestExternally(
  url: string | null | undefined,
  options?: {
    openTarget?: GithubPullRequestOpenTarget;
    openUrl?: (url: string) => void;
  }
): boolean {
  const target = options?.openTarget ?? githubPullRequestOpenTarget();
  if (target !== 'github') return false;
  const externalUrl = githubExternalUrl(url);
  if (!externalUrl) return false;
  (options?.openUrl ?? openExternalUrl)(externalUrl);
  return true;
}
