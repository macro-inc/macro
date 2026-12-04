import { type Span, Telemetry } from '@macro-inc/observability';
import { z } from 'zod';
import {
  type BrowserConnection,
  BrowserUnavailableError,
  RendererBusyError,
  withFreshPage,
} from '../canvas/browser';

declare global {
  interface Window {
    /** Defined by the web app's `artifact-render.html`; resolves once the
     * framed artifact is ready and its requests have settled. */
    renderArtifactPreview: (payload: {
      documentId: string;
      frameUrl: string;
      credential: string | null;
      ownDatabaseId: string | null;
    }) => Promise<{ ok: true } | { ok: false; reason: string }>;
  }
}

export type ArtifactPreviewConfig = BrowserConnection & {
  /** The web app's render host page, on an app origin allowed to frame artifacts. */
  ARTIFACT_RENDER_URL: string;
};

const httpUrl = z
  .string()
  .max(16_384)
  .refine((value) => {
    if (!URL.canParse(value)) return false;
    const { protocol } = new URL(value);
    return protocol === 'https:' || protocol === 'http:';
  });

/** What the document storage service sends for one preview. */
export const artifactPreviewRequest = z
  .object({
    documentId: z.string().uuid(),
    version: z.number().int().min(1),
    /** Carries a content token in its fragment: never logged or recorded. */
    frameUrl: httpUrl,
    /** A bearer token: never logged or recorded. */
    credential: z.string().max(16_384).nullable(),
    ownDatabaseId: z.string().max(200).nullable(),
  })
  .strict();
export type ArtifactPreviewRequest = z.infer<typeof artifactPreviewRequest>;

export type ArtifactPreview =
  | { outcome: 'ok'; image: Uint8Array<ArrayBuffer> }
  | { outcome: 'not_ready' }
  | { outcome: 'too_large' }
  | { outcome: 'busy' }
  | { outcome: 'timeout' }
  | { outcome: 'error' };

const TIMEOUT_MS = 20_000;
const MAX_IMAGE_BYTES = 512 * 1024;

const hostResult = z.object({ ok: z.boolean(), reason: z.string().optional() });

/**
 * Replaces the request's secrets in text that may echo them, such as a browser
 * error. The fragment is also redacted alone, since an error may print the URL
 * in another form.
 */
function redact(text: string, request: ArtifactPreviewRequest): string {
  const fragment = new URL(request.frameUrl).hash.slice(1);
  const secrets = [request.frameUrl, fragment, request.credential].filter(
    (value): value is string => Boolean(value)
  );
  return secrets.reduce(
    (result, secret) => result.split(secret).join('[redacted]'),
    text
  );
}

/**
 * Screenshots one artifact page as a 640x400 WebP thumbnail: the render host
 * frames the artifact in a 1280x800 viewport rendered at half scale. Every
 * failure becomes an outcome, so the caller only maps outcomes to responses.
 */
export async function renderArtifactPreview(
  config: ArtifactPreviewConfig,
  request: ArtifactPreviewRequest,
  callerSignal: AbortSignal
): Promise<ArtifactPreview> {
  return Telemetry.span('artifact.preview.render', async (span) => {
    span.setAttr('artifact.document_id', request.documentId);
    span.setAttr('artifact.version', request.version);

    const timeout = AbortSignal.timeout(TIMEOUT_MS);
    const signal = AbortSignal.any([callerSignal, timeout]);

    const preview = await capture(config, request, signal, span).catch(
      (error: unknown): ArtifactPreview => {
        if (timeout.aborted) return { outcome: 'timeout' };

        if (
          error instanceof RendererBusyError ||
          error instanceof BrowserUnavailableError
        )
          return { outcome: 'busy' };

        const message = error instanceof Error ? error.message : String(error);
        span.error(new Error(redact(message, request)));
        return { outcome: 'error' };
      }
    );

    // A too-large image is a failed render; its size is already recorded.
    if (preview.outcome === 'too_large') {
      span.error(new Error('Artifact preview image exceeds 512 KiB.'));
      span.setAttr('artifact.preview.outcome', 'error');
    } else {
      span.setAttr('artifact.preview.outcome', preview.outcome);
    }
    return preview;
  });
}

async function capture(
  config: ArtifactPreviewConfig,
  request: ArtifactPreviewRequest,
  signal: AbortSignal,
  span: Span
): Promise<ArtifactPreview> {
  // Closing the page's context on abort fails its pending calls, but a hung
  // browser call may still never settle, so the abort also ends the wait.
  const aborted = new Promise<never>((_, reject) => {
    signal.addEventListener('abort', () => reject(signal.reason), {
      once: true,
    });
  });
  aborted.catch(() => {});

  const work = withFreshPage(
    config,
    { url: config.ARTIFACT_RENDER_URL, width: 1280, height: 800, scale: 0.5 },
    signal,
    async (page): Promise<ArtifactPreview> => {
      const ready = await Telemetry.span('artifact.preview.ready', async () => {
        await page.waitForFunction(
          'typeof window.renderArtifactPreview === "function"'
        );
        const result = await page.evaluate(
          (payload) => window.renderArtifactPreview(payload),
          {
            documentId: request.documentId,
            frameUrl: request.frameUrl,
            credential: request.credential,
            ownDatabaseId: request.ownDatabaseId,
          }
        );
        return hostResult.parse(result);
      });
      if (!ready.ok) {
        span.setAttr(
          'artifact.preview.not_ready_reason',
          redact(ready.reason ?? '', request).slice(0, 200)
        );
        return { outcome: 'not_ready' };
      }

      signal.throwIfAborted();
      const image = await Telemetry.span('artifact.preview.screenshot', () =>
        page.screenshot({ type: 'webp', quality: 80 })
      );
      span.setAttr('artifact.preview.bytes', image.byteLength);
      if (image.byteLength > MAX_IMAGE_BYTES) return { outcome: 'too_large' };
      return { outcome: 'ok', image: Uint8Array.from(image) };
    }
  );
  work.catch(() => {});
  return Promise.race([work, aborted]);
}
