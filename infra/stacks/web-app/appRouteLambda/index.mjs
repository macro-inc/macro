
import { readFileSync } from 'fs';
import { fileURLToPath } from 'url';
import { dirname, join } from 'path';

const __filename = fileURLToPath(import.meta.url);
const __dirname = dirname(__filename);
const template = readFileSync(join(__dirname, 'index.html'), 'utf-8');
const PREVIEW_URL = process.env.PREVIEW_URL;
const HTML_HEADERS = {
  'Content-Type': 'text/html',
  'Cache-Control': 'no-store',
};
const DEFAULT_TITLE = 'AI Workspace';
// The function times out after 3 s and its URL answers that with a 502, which
// CloudFront shows as an error page. Cold starts take up to ~2.3 s with the
// fetch, so stop waiting for a title at 2.5 s and serve the app without one.
const PREVIEW_TIMEOUT_MS = 2500;

function escapeHtmlText(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

function withTitle(title) {
  return template.replace(
    /<head[^>]*>/i,
    () => `<head><title data-sm="">Macro - ${escapeHtmlText(title)}</title>`
  );
}

export const handler = async (event) => {
  const rawPath = event.rawPath;
  const fileName = rawPath.split('/').pop();
  // If the request is for a file or template is empty, returns 404
  if ((!rawPath.includes('@') && fileName.includes('.') && fileName !== 'index.html') || !template) {
    return {
      statusCode: '404',
      headers: HTML_HEADERS,
      body: 'Not Found',
    };
  }

  const path = event.requestContext.http.path;
  try {
    // Get the document name from DSS
    const blockName = path.split('/')[2];
    if (blockName === 'chat' || blockName === 'channel') {
      return {
        statusCode: '200',
        headers: HTML_HEADERS,
        body: template,
      };
    }
    // Booking ids are not documents, so the preview has no name for them.
    if (blockName === 'book' || blockName === 'booking') {
      return {
        statusCode: '200',
        headers: HTML_HEADERS,
        body: withTitle(DEFAULT_TITLE),
      };
    }
    const documentUuid = path.split('/')[3];
    const preview = await fetch(PREVIEW_URL, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
      },
      body: JSON.stringify({
        document_ids: [documentUuid],
      }),
      signal: AbortSignal.timeout(PREVIEW_TIMEOUT_MS),
    });
    const previewResult = await preview.json();
    const documentName = previewResult.previews[0].document_name;
    // Update the html page title with the document name
    const body = withTitle(documentName ?? DEFAULT_TITLE);

    // Return the response
    return {
      statusCode: '200',
      headers: HTML_HEADERS,
      body,
    };
  } catch (error) {
    console.error('Error building response:', error);
    return {
      statusCode: '200',
      headers: HTML_HEADERS,
      body: template,
    };
  }
}
