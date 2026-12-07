import { SERVER_HOSTS } from '../constant/servers';

/**
 * GitHub blob and `/raw/` links are HTML redirect pages, not image bytes.
 * Markdown `![alt](https://github.com/…/blob/…png?raw=true)` is the usual
 * form in PR descriptions; the browser's COEP + `crossorigin` check fails on
 * the github.com 302 (no CORS), so the image never loads. Point at the raw
 * file host instead.
 */
export function githubRawImageUrl(src: string): string {
  let url: URL;
  try {
    url = new URL(src);
  } catch {
    return src;
  }
  if (url.hostname !== 'github.com' && url.hostname !== 'www.github.com') {
    return src;
  }

  const parts = url.pathname.split('/').filter(Boolean);
  if (parts.length < 4) return src;
  const [owner, repo, kind, ...rest] = parts;
  if (kind !== 'blob' && kind !== 'raw') return src;
  if (rest.length === 0) return src;

  if (rest[0] === 'refs' && (rest[1] === 'heads' || rest[1] === 'tags')) {
    rest.splice(0, 2);
    if (rest.length === 0) return src;
  }

  return `https://raw.githubusercontent.com/${owner}/${repo}/${rest.join('/')}`;
}

/**
 * Rewrite an external image URL to load through the image proxy service.
 *
 * The app is served with `Cross-Origin-Embedder-Policy: require-corp`, so
 * cross-origin images are blocked unless the host opts in via CORP/CORS
 * headers. The proxy fetches the upstream image server-side and responds
 * with `Cross-Origin-Resource-Policy: cross-origin`, so proxied images
 * always render. Non-HTTP(S) URLs (e.g. `data:`) are returned unchanged.
 */
export function proxyImageUrl(src: string): string {
  if (!src.startsWith('http://') && !src.startsWith('https://')) return src;
  return `${SERVER_HOSTS['image-proxy-service']}/proxy?url=${encodeURIComponent(src)}`;
}

/** URL to put on an `<img>` for a remote markdown image. */
export function displayImageUrl(src: string): string {
  // Static files and Klipy's GIF CDN are public and send their own CORS
  // headers, so they do not need the authenticated proxy.
  if (
    src.startsWith(`${SERVER_HOSTS['static-file']}/`) ||
    src.startsWith('https://static.klipy.com/')
  ) {
    return src;
  }
  return proxyImageUrl(githubRawImageUrl(src));
}

const GITHUB_ATTACHMENT_ID =
  '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}';
const GITHUB_ATTACHMENT_PATH = new RegExp(
  `^/(?:user-attachments/assets|[^/]+/[^/]+/assets/\\d+)/${GITHUB_ATTACHMENT_ID}$`,
  'i'
);
const GITHUB_SIGNED_ATTACHMENT_PATH = new RegExp(
  `^/\\d+/\\d+-${GITHUB_ATTACHMENT_ID}(?:\\.[a-z0-9]+)?$`,
  'i'
);

/**
 * Whether `src` is a file uploaded to a GitHub comment or description. GitHub
 * serves one from a private repository only to signed-in people with access,
 * so the anonymous image proxy cannot load it. Matches the attachment URLs the
 * pull request image route accepts.
 */
function isGithubAttachmentUrl(src: string): boolean {
  let url: URL;
  try {
    url = new URL(src);
  } catch {
    return false;
  }
  if (url.protocol !== 'https:' || url.port || url.username) return false;
  if (url.hostname === 'github.com') {
    return GITHUB_ATTACHMENT_PATH.test(url.pathname);
  }
  if (url.hostname === 'private-user-images.githubusercontent.com') {
    return GITHUB_SIGNED_ATTACHMENT_PATH.test(url.pathname);
  }
  return false;
}

const githubPullRequestsPrefix = () =>
  `${SERVER_HOSTS['document-storage-service']}/github_pull_requests/`;

/**
 * URL to put on an `<img>` for a remote markdown image on the pull request
 * behind foreign entity record `pullRequestId`. GitHub attachments load
 * through the pull request's image route, which reads them with the viewer's
 * GitHub access; every other image is a {@link displayImageUrl}.
 */
export function pullRequestImageUrl(
  pullRequestId: string,
  src: string
): string {
  if (!isGithubAttachmentUrl(src)) return displayImageUrl(src);
  return `${githubPullRequestsPrefix()}${encodeURIComponent(pullRequestId)}/image?url=${encodeURIComponent(src)}`;
}

/**
 * Whether `src` authenticates by session cookie: the image proxy or a pull
 * request's image route. A cross-origin request only sends the cookie with
 * credentials (`crossorigin="use-credentials"` on an `<img>`,
 * `credentials: 'include'` on a fetch).
 */
export function isSessionImageUrl(src: string): boolean {
  if (src.startsWith(`${SERVER_HOSTS['image-proxy-service']}/proxy?`)) {
    return true;
  }
  const prefix = githubPullRequestsPrefix();
  if (!src.startsWith(prefix)) return false;
  return /^[^/?#]+\/image\?/.test(src.slice(prefix.length));
}
