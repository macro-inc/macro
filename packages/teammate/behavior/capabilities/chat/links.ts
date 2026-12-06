/**
 * Macro items as chips, never links. The charter asks the agent to name a
 * Macro item with its mention tag, but it sometimes writes the item's URL
 * instead (or a Markdown link to it): every message it sends goes through
 * `mentionLinks` first, which turns each link to one Macro item on the
 * agent's own web app into that item's mention, so it shows as a chip.
 *
 * A link to another site, to another environment's app (its item doesn't
 * exist here), or to a Macro page that is no one item (the agent's screen)
 * stays a link. Code, and anything already inside a tag, is left as it is.
 */

/**
 * `/app/<segment>/<id>` segments that name one item, and the mention's
 * `blockName` for each: the web app's `:type/:id` route, the SDK's
 * `webUrl()` forms and the tasks, channels and mail views. Agent sessions
 * and people take other tags and have no such link.
 */
const blockBySegment: Readonly<Record<string, string>> = {
  md: 'md',
  task: 'task',
  tasks: 'task',
  snippet: 'snippet',
  skill: 'skill',
  write: 'write',
  pdf: 'pdf',
  code: 'code',
  image: 'image',
  canvas: 'canvas',
  spreadsheet: 'spreadsheet',
  csv: 'csv',
  pptx: 'pptx',
  video: 'video',
  channel: 'channel',
  channels: 'channel',
  email: 'email',
  mail: 'email',
  chat: 'chat',
  call: 'call',
  database: 'database',
  form: 'form',
  initiative: 'initiative',
  project: 'project',
  routine: 'routine',
  routines: 'routine',
};

/** Query parameters that never narrow what a link opens. */
const ignoredParams = new Set(['referral_code']);

const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

const parsed = (url: string): URL | undefined => {
  try {
    return new URL(url);
  } catch {
    return undefined;
  }
};

const host = (url: URL): string =>
  url.hostname.toLowerCase().replace(/^www\./, '');

/** The mention tag for a link to one Macro item on `appOrigin`, or undefined when it is no such link. */
export const mentionOf = (
  url: string,
  appOrigin: string
): string | undefined => {
  const link = parsed(url);
  const origin = parsed(appOrigin);
  if (link === undefined || origin === undefined) return undefined;
  if (link.protocol !== 'https:' && link.protocol !== 'http:') return undefined;
  if (host(link) !== host(origin)) return undefined;
  const segments = link.pathname.split('/').filter((part) => part !== '');
  const [app, segment, id] = segments;
  if (
    segments.length !== 3 ||
    app !== 'app' ||
    segment === undefined ||
    id === undefined
  )
    return undefined;
  const blockName = blockBySegment[segment.toLowerCase()];
  if (blockName === undefined || !uuid.test(id)) return undefined;
  const blockParams: Record<string, string> = {};
  link.searchParams.forEach((value, key) => {
    if (value !== '' && !ignoredParams.has(key)) blockParams[key] = value;
  });
  return `<m-document-mention>${JSON.stringify({
    documentId: id,
    documentName: '',
    blockName,
    blockParams,
  })}</m-document-mention>`;
};

/**
 * Parts of a message never rewritten: fenced code (backticks or tildes),
 * inline code, a tag with its payload (a mention, a link chip), whose JSON
 * may hold a URL, and an HTML tag with attributes (an `href`).
 */
const untouched =
  /```[\s\S]*?```|~~~[\s\S]*?~~~|`[^`\n]*`|<(m-[a-z-]+)>[\s\S]*?<\/\1>|<[a-zA-Z][\w-]*\s[^<>]*=[^<>]*>/g;
/**
 * An image (left alone: a chip can't show it), a Markdown link with an
 * optional title, an autolink in angle brackets, or a bare URL. A bare URL's
 * closing punctuation is the sentence's.
 */
const links =
  /!\[[^\]\n]*\]\([^)\n]*\)|\[[^\]\n]*\]\((https?:\/\/[^\s)]+)(?:\s+"[^"\n]*")?\)|<(https?:\/\/[^\s<>]+)>|https?:\/\/[^\s<>()[\]`"']+/g;
const trailing = /[.,;:!?*_]+$/;

const rewrite = (text: string, appOrigin: string): string =>
  text.replace(
    links,
    (whole: string, linked: string | undefined, angled: string | undefined) => {
      if (whole.startsWith('!')) return whole;
      const target = linked ?? angled;
      if (target !== undefined) return mentionOf(target, appOrigin) ?? whole;
      const end = trailing.exec(whole)?.[0] ?? '';
      const url = whole.slice(0, whole.length - end.length);
      const mention = mentionOf(url, appOrigin);
      return mention === undefined ? whole : `${mention}${end}`;
    }
  );

/** The message with every link to one Macro item on `appOrigin` written as that item's mention. */
export const mentionLinks = (text: string, appOrigin: string): string => {
  let out = '';
  let from = 0;
  for (const kept of text.matchAll(untouched)) {
    out += rewrite(text.slice(from, kept.index), appOrigin) + kept[0];
    from = kept.index + kept[0].length;
  }
  return out + rewrite(text.slice(from), appOrigin);
};
