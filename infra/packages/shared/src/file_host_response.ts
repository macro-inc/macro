/**
 * Viewer-response CloudFront Function for the hosts that serve stored files
 * by signed URL (document locations, call recordings, email attachments).
 *
 * The uploader or the sender of a mail picks a file's content type, and a
 * browser that opens the link renders what that type says, on our domain: an
 * SVG, HTML or XML file would run its script with the standing of a
 * `macro.com` page. Only types a browser shows as passive media stay inline.
 * Every other response gets a sandboxing CSP, so nothing in it runs even
 * where the browser renders it (`<object>`, `<embed>`), and a successful one
 * downloads instead of opening. CloudFront skips viewer-response functions
 * when the origin answers 400 or more; those bodies are S3's own error
 * documents, never stored bytes.
 *
 * `<img>`, `<video>` and `fetch()` ignore both headers, so the app's own uses
 * keep working. It runs on cache hits too, so it covers files stored before
 * it. Redirects and 304s are left alone: a 304 names no type, and its headers
 * would replace the cached file's.
 */
export const FILE_HOST_RESPONSE_FUNCTION = `
var INLINE_TYPES = [
  'application/pdf',
  'image/avif',
  'image/bmp',
  'image/gif',
  'image/heic',
  'image/heif',
  'image/jpeg',
  'image/jpg',
  'image/png',
  'image/tiff',
  'image/vnd.microsoft.icon',
  'image/webp',
  'image/x-icon'
];
var INLINE_PREFIXES = ['audio/', 'video/'];
var ESSENCE = /^[a-z0-9!#$&^_.+-]+\\/[a-z0-9!#$&^_.+-]+$/;
var SANDBOX = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

function single(header) {
  if (!header || (header.multiValue && header.multiValue.length > 1)) {
    return null;
  }
  // A browser reads a value with any byte outside printable ASCII as no
  // type and sniffs the body; lowercasing would also turn U+212A into 'k'.
  if (/[^\\t\\x20-\\x7e]/.test(header.value)) return null;
  return header.value;
}

function showsInline(header) {
  var value = single(header);
  if (value === null) return false;
  value = value.toLowerCase();
  // A browser reads the last of comma-separated types: 'video/mp4,text/html'
  // is HTML.
  if (value.indexOf(',') !== -1) return false;
  // Only HTTP whitespace: a browser reads 'image/png' plus any other
  // trailing character as no type at all, and sniffs the body.
  var essence = value.split(';')[0].replace(/^[ \\t]+|[ \\t]+$/g, '');
  if (!ESSENCE.test(essence)) return false;
  if (INLINE_TYPES.indexOf(essence) !== -1) return true;
  for (var i = 0; i < INLINE_PREFIXES.length; i++) {
    if (essence.indexOf(INLINE_PREFIXES[i]) === 0) return true;
  }
  return false;
}

// Keeps a stored disposition's parameters (its filename), whatever type it
// named.
function attachment(header) {
  var value = single(header);
  if (value === null) return 'attachment';
  var params = value.indexOf(';');
  return params === -1 ? 'attachment' : 'attachment' + value.slice(params);
}

function handler(event) {
  var response = event.response;
  var headers = response.headers;
  if (response.statusCode >= 300 && response.statusCode < 400) {
    return response;
  }
  headers['x-content-type-options'] = { value: 'nosniff' };
  if (showsInline(headers['content-type'])) return response;
  headers['content-security-policy'] = { value: SANDBOX };
  if (response.statusCode < 300) {
    headers['content-disposition'] = {
      value: attachment(headers['content-disposition'])
    };
  }
  return response;
}
`;
