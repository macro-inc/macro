import './polyfills/prism';

import { fromHono } from 'chanfana';
import { Hono, type MiddlewareHandler } from 'hono';
import { AgentAnnouncementEndpoint } from './endpoints/agent-announcement';
import { AgentContextEndpoint } from './endpoints/agent-context';
import { CognitionPresignedEndpoint } from './endpoints/cognition-presigned';
import { CognitionTextEndpoint } from './endpoints/cognition-text';
import { CognitionV2Endpoint } from './endpoints/cognition-v2';
import { CommentMarkEndpoint } from './endpoints/comment-mark';
import { CommentOnlyChangeEndpoint } from './endpoints/comment-only-change';
import { ExtractReplyEndpoint } from './endpoints/extract-reply';
import { HtmlEndpoint } from './endpoints/html';
import { ImageMarkdownEndpoint } from './endpoints/image-markdown';
import { MarkdownEndpoint } from './endpoints/markdown';
import { MarkdownSnapshotEndpoint } from './endpoints/markdown-snapshot';
import { MentionsEndpoint } from './endpoints/mentions';
import { NotionLinksEndpoint } from './endpoints/notion-links';
import { NotionSnapshotEndpoint } from './endpoints/notion-snapshot';
import { PlaintextEndpoint } from './endpoints/plaintext';
import { SearchTextEndpoint } from './endpoints/search-text';
import { TextMaskEndpoint, TextUnmaskEndpoint } from './endpoints/text-mask';
import { XmlEndpoint } from './endpoints/xml';
import { sameSecret } from './lib/same-secret';

type Bindings = {
  INTERNAL_AUTH_KEY: string;
  SYNC_SERVICE_AUTH_KEY: string;
  SYNC_SERVICE_URL: string;
};

const app = new Hono<{ Bindings: Bindings }>();

// Apply internal auth middleware only to API endpoints
const internalAuth: MiddlewareHandler<{ Bindings: Bindings }> = async (
  c,
  next
) => {
  const authKey = c.req.header('x-internal-auth-key');
  const expected = c.env.INTERNAL_AUTH_KEY;
  if (!authKey || !expected || !sameSecret(authKey, expected)) {
    return c.json({ error: 'Unauthorized' }, 401);
  }
  await next();
};

app.use('/plaintext/*', internalAuth);
app.use('/cognition/*', internalAuth);
app.use('/cognitionv2/*', internalAuth);
app.use('/search/*', internalAuth);
app.use('/xml/*', internalAuth);
app.use('/markdown/*', internalAuth);
app.use('/comment-mark/*', internalAuth);
app.use('/comment-only-change', internalAuth);
app.use('/snapshot/*', internalAuth);
app.use('/mentions', internalAuth);
app.use('/extract-reply', internalAuth);
app.use('/agent-announcement', internalAuth);
app.use('/agent-context', internalAuth);
app.use('/image-markdown', internalAuth);
app.use('/text/*', internalAuth);
app.use('/internal/health', internalAuth);

const openapi = fromHono(app, {
  docs_url: '/',
  schema: {
    info: {
      title: 'Lexical Service API',
      version: '1.0.0',
      description: 'API for converting Lexical documents to various formats',
    },
  },
});

openapi.get('/health', (c) => c.json({ message: 'Healthy' }));
openapi.get('/plaintext/:docId', PlaintextEndpoint);
openapi.get('/cognition/presigned', CognitionPresignedEndpoint);
openapi.get('/cognition/:docId', CognitionTextEndpoint);
openapi.get('/cognitionv2/:docId', CognitionV2Endpoint);
openapi.get('/search/:docId', SearchTextEndpoint);
openapi.get('/markdown/:docId', MarkdownEndpoint);
openapi.get('/comment-mark/:docId/:markId', CommentMarkEndpoint);
openapi.post('/comment-only-change', CommentOnlyChangeEndpoint);
openapi.get('/xml/:docId', XmlEndpoint);
openapi.post('/snapshot/markdown', MarkdownSnapshotEndpoint);
openapi.post('/snapshot/notion', NotionSnapshotEndpoint);
openapi.post('/snapshot/notion-links', NotionLinksEndpoint);
openapi.post('/html', HtmlEndpoint);
openapi.post('/mentions', MentionsEndpoint);
openapi.post('/extract-reply', ExtractReplyEndpoint);
openapi.post('/agent-announcement', AgentAnnouncementEndpoint);
openapi.post('/agent-context', AgentContextEndpoint);
openapi.post('/image-markdown', ImageMarkdownEndpoint);
openapi.post('/text/mask', TextMaskEndpoint);
openapi.post('/text/unmask', TextUnmaskEndpoint);
openapi.get('/internal/health', (c) => c.json({ status: 'healthy' }));

export default app;
