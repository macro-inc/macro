import type { MarkdownImageSource } from '@core/component/LexicalMarkdown/context/MarkdownImageSourceContext';
import { SERVER_HOSTS } from '@core/constant/servers';
import { displayImageUrl } from '@core/util/imageProxy';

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
export function isGithubAttachmentUrl(src: string): boolean {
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

type PullRequestImageContext = {
  /** The foreign entity record of the pull request, once the page has it. */
  pullRequestId: string | undefined;
  /** Running in the desktop or mobile app. */
  native: boolean;
};

/**
 * Where to load a remote markdown image on a pull request's page. A GitHub
 * attachment loads through the pull request's image route, which reads it
 * with the viewer's GitHub access and authenticates by session cookie; every
 * other image is a {@link displayImageUrl}. The native apps keep the session
 * cookie outside their webview, so there attachments use the image proxy too.
 */
export function pullRequestImageSource(
  context: PullRequestImageContext,
  src: string
): MarkdownImageSource {
  if (!context.pullRequestId || context.native || !isGithubAttachmentUrl(src)) {
    return { src: displayImageUrl(src), credentials: false };
  }
  return {
    src: `${SERVER_HOSTS['document-storage-service']}/github_pull_requests/${encodeURIComponent(context.pullRequestId)}/image?url=${encodeURIComponent(src)}`,
    credentials: true,
  };
}
