import { zValidator } from '@hono/zod-validator';
import { Hono } from 'hono';
import { bodyLimit } from 'hono/body-limit';
import {
  artifactPreviewRequest,
  renderArtifactPreview,
} from '../artifact-preview/render';
import type { Bindings } from '../env';
import { keyMatches } from '../internal-auth';

const app = new Hono<{ Bindings: Bindings }>();

// Server-to-server only (document storage service). The raw binding is read
// because this route needs no model keys, which `getEnv` requires.
app.use('*', async (c, next) => {
  if (!keyMatches(c.env.INTERNAL_API_KEY, c.req.header('x-internal-auth-key')))
    return c.json({ error: 'unauthorized' }, 401);
  return next();
});
app.use('*', bodyLimit({ maxSize: 64 * 1024 }));

// The body carries a content token and a bearer credential, so a validation
// failure answers without echoing any of it.
app.post(
  '/',
  zValidator('json', artifactPreviewRequest, (result, c) => {
    if (!result.success) return c.json({ error: 'invalid_request' }, 400);
  }),
  async (c) => {
    const preview = await renderArtifactPreview(
      c.env,
      c.req.valid('json'),
      c.req.raw.signal
    );
    switch (preview.outcome) {
      case 'ok':
        return c.body(preview.image, 200, { 'content-type': 'image/webp' });
      case 'not_ready':
        return c.json({ error: 'page_not_ready' }, 422);
      case 'too_large':
        return c.json({ error: 'image_too_large' }, 502);
      case 'busy':
        return c.json({ error: 'renderer_busy' }, 503);
      case 'timeout':
        return c.json({ error: 'timeout' }, 504);
      case 'error':
        return c.json({ error: 'render_failed' }, 502);
    }
  }
);

export default app;
