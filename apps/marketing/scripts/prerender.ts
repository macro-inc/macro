import downloadRedirects from '../seo/download-redirects.json';
import redirects from '../seo/page-redirects.json';
/**
 * Build-time Solid SSR for the homepage and public feature pages.
 *
 * Runs after `vite build` and `vite build -c vite.prerender.config.ts`:
 * renders feature/blog routes with Solid's renderToStringAsync and
 * writes them to `dist/<route>/index.html` (plus sitemap.xml and robots.txt).
 * The deployed S3 bucket then serves real, content-complete HTML to crawlers
 * and agents that do not execute JavaScript. The homepage hydrates the same
 * DOM in browsers; legacy feature routes retain their existing client boot.
 *
 * Usage: bun scripts/prerender.ts
 * Env:   VITE_APP_BASE_URL — public origin used for sitemap/robots/JSON-LD
 *        (defaults to https://macro.com, matching src/app/utils/utilBaseUrl.ts).
 */

import fs from 'node:fs';
import path from 'node:path';
import { Window as HappyWindow } from 'happy-dom';
import type { PageSeo } from '../src/app/utils/utilSeo';
import { verifyHomepage } from './verifyHomepage';

// Scene modules parse their SVG sources with DOMParser at import time;
// happy-dom (pure JS, no browser) provides it for the SSR render.
(globalThis as Record<string, unknown>).DOMParser = new HappyWindow().DOMParser;

// Built by vite.prerender.config.ts; compiled for SSR so component bodies run
// without a DOM. Imported dynamically so the polyfill above is in place first.
const {
  renderPage,
  renderHomepage,
  buildSeoTagsHtml,
  canonicalUrl,
  themeHtmlStyle,
  criticalCss,
  postRoutes,
  documentationRoutes,
} = (await import(
  // @ts-expect-error -- untyped build artifact; the cast restores the types
  '../dist-prerender/prerenderEntry.js'
)) as typeof import('./prerenderEntry');

const DIST_DIR = path.resolve(import.meta.dirname, '../dist');
const BASE_URL = (process.env.VITE_APP_BASE_URL || 'https://macro.com').replace(
  /\/$/,
  ''
);

// Used as <lastmod> for routes without their own published date, so the sitemap
// reflects when the site was last rebuilt.
const BUILD_DATE = new Date().toISOString().slice(0, 10);

// /test (internal playground) is intentionally not prerendered or listed.
// The /mobile-signup* paths are prerendered because a direct hit has to resolve
// to real HTML (CloudFront rewrites extensionless paths to <route>/index.html,
// so an unbuilt route 404s). They only forward old links to app signup, set
// `noindex`, and are kept out of the sitemap.
const STATIC_ROUTES = [
  '/wall-of-love',
  '/replace-apps',
  '/demo',
  '/jobs',
  '/legal',
  '/terms',
  '/privacy',
  '/delete-account',
  '/dpa',
  '/posts',
  '/tasks',
  '/email',
  '/documents',
  '/channels',
  '/calls',
  '/crm',
  '/agents',
  '/github',
  '/spreadsheets',
  '/databases',
  '/forms',
  '/canvas',
  '/snippets',
  '/calendar',
  '/booking-links',
  '/drive',
  '/routines',
  '/skills',

  '/pricing',
  '/download',
  '/tour',
  '/partners',
  '/partners/terms',
  '/official-partners',
  '/mobile-signup',
  '/mobile-signup-sent',
];

// Lazy-loaded route modules, used to look up each route's code-split JS/CSS in
// the build manifest so prerendered pages link their stylesheets up front (no
// flash of unstyled content) and preload their chunks.
const ROUTE_MODULES: Array<[RegExp, string]> = [
  [/^\/$/, 'src/features/marketing/components/HomepageSections.tsx'],
  [/^\/forms$/, 'src/features/marketing/views/ProductFormsPage.tsx'],
  [
    /^\/(spreadsheets|databases|canvas|snippets|calendar|booking-links|drive|routines|skills)$/,
    'src/features/marketing/views/WorkspaceFeaturePage.tsx',
  ],
  [
    /^\/docs(?:\/.*)?$/,
    'src/features/documentation/views/DocumentationPage.tsx',
  ],
  [/^\/demo$/, 'src/app/routes/RouteDemo.tsx'],
  [/^\/jobs$/, 'src/app/routes/RouteJobs.tsx'],
  [/^\/wall-of-love$/, 'src/app/routes/RouteWallOfLove.tsx'],
  [/^\/replace-apps$/, 'src/features/marketing/views/ReplaceAppsPage.tsx'],
  [/^\/legal$/, 'src/app/routes/RouteLegal.tsx'],
  [/^\/terms$/, 'src/app/routes/RouteTerms.tsx'],
  [/^\/privacy$/, 'src/app/routes/RoutePrivacy.tsx'],
  [/^\/delete-account$/, 'src/app/routes/RouteDeleteAccount.tsx'],
  [/^\/dpa$/, 'src/app/routes/RouteDpa.tsx'],
  [/^\/tasks$/, 'src/app/routes/RouteTasks.tsx'],
  [/^\/email$/, 'src/app/routes/RouteEmail.tsx'],
  [/^\/documents$/, 'src/features/marketing/views/ProductDocumentsPage.tsx'],
  [/^\/channels$/, 'src/features/marketing/views/ProductChannelsPage.tsx'],
  [/^\/calls$/, 'src/features/marketing/views/ProductCallsPage.tsx'],
  [/^\/crm$/, 'src/app/routes/RouteCrm.tsx'],
  [/^\/agents$/, 'src/features/marketing/views/ProductAgentsPage.tsx'],
  [/^\/github$/, 'src/features/marketing/views/ProductReviewsPage.tsx'],
  [/^\/pricing$/, 'src/app/routes/RoutePricing.tsx'],
  [/^\/download$/, 'src/app/routes/RouteDownload.tsx'],
  [/^\/tour$/, 'src/features/marketing/views/SalesPage.tsx'],
  [/^\/partners$/, 'src/app/routes/RoutePartners.tsx'],
  [/^\/partners\/terms$/, 'src/app/routes/RoutePartnerTerms.tsx'],
  [/^\/official-partners$/, 'src/app/routes/RouteOfficialPartners.tsx'],
  [/^\/mobile-signup(-sent)?$/, 'src/app/routes/RouteMobileSignupRedirect.tsx'],
  [/^\/posts$/, 'src/routes/posts/index.tsx'],
  [/^\/posts\/.+$/, 'src/routes/posts/PostPage.tsx'],
];

interface ManifestChunk {
  file: string;
  name?: string;
  isDynamicEntry?: boolean;
  css?: string[];
  imports?: string[];
}
type Manifest = Record<string, ManifestChunk>;

/** All JS and CSS files a manifest entry pulls in, including static imports. */
function collectChunkAssets(
  manifest: Manifest,
  key: string
): { js: string[]; css: string[] } {
  // Vite may emit a shared dynamic route under a generated _Name-hash.js key
  // rather than its source path (CRM does this). Resolve that real entry too.
  const candidates = manifest[key]
    ? [key]
    : Object.keys(manifest).filter(
        (candidate) =>
          manifest[candidate].isDynamicEntry &&
          manifest[candidate].name === path.basename(key, path.extname(key))
      );
  if (candidates.length !== 1)
    throw new Error(
      `Expected one built route entry for ${key}, found ${candidates.length}`
    );
  const js = new Set<string>();
  const css = new Set<string>();
  const visit = (k: string) => {
    const chunk = manifest[k];
    if (!chunk) throw new Error(`Missing static route dependency: ${k}`);
    if (js.has(chunk.file)) return;
    js.add(chunk.file);
    for (const c of chunk.css ?? []) css.add(c);
    for (const imp of chunk.imports ?? []) visit(imp);
  };
  visit(candidates[0]);
  return { js: [...js], css: [...css] };
}

// Short, human-readable names for each route, used for breadcrumb trails.
// Google promotes these into the per-page hierarchy shown under a result.
const ROUTE_LABELS: Record<string, string> = {
  '/': 'Home',
  '/wall-of-love': 'Wall of love',
  '/replace-apps': 'Replace 27+ apps',
  '/jobs': 'Careers',
  '/legal': 'Legal',
  '/terms': 'Terms',
  '/privacy': 'Privacy',
  '/delete-account': 'Delete your account',
  '/dpa': 'Data Processing Agreement',
  '/posts': 'Blog',
  '/tasks': 'Tasks',
  '/email': 'Macro Mail',
  '/documents': 'Documents',
  '/channels': 'Channels',
  '/calls': 'Calls',
  '/crm': 'CRM',
  '/agents': 'Agents',
  '/github': 'GitHub',
  '/pricing': 'Pricing',
  '/download': 'Download',
  '/tour': 'Macro tour',
  '/partners': 'Partner Program',
  '/partners/terms': 'Partner Program Terms',
  '/official-partners': 'Official partners',
  '/mobile-signup': 'Start for free',
  '/mobile-signup-sent': 'Start for free',
};

// Product/feature pages, each describing one part of the Macro app. Used to
// emit a SoftwareApplication block per page so the product pages carry their own
// structured data (not just the site-wide one on the homepage). Names are the
// product names used in copy, independent of the marketing <title>.
const FEATURE_APPS: Record<string, string> = {
  '/tasks': 'Macro Tasks',
  '/email': 'Macro Mail',
  '/documents': 'Macro Docs',
  '/channels': 'Macro Chat',
  '/calls': 'Macro Calls',
  '/crm': 'Macro CRM',
  '/github': 'Macro Reviews',
};

// Sitemap importance/freshness hints, by route. Higher priority and more
// frequent changefreq for the homepage and product pages; lower for legal pages.
function sitemapHints(route: string): { priority: string; changefreq: string } {
  if (route === '/') return { priority: '1.0', changefreq: 'weekly' };
  if (
    route === '/legal' ||
    route === '/terms' ||
    route === '/privacy' ||
    route === '/delete-account' ||
    route === '/dpa' ||
    route === '/partners/terms'
  )
    return { priority: '0.3', changefreq: 'yearly' };
  if (route === '/posts' || /^\/posts\/.+$/.test(route))
    return { priority: '0.6', changefreq: 'weekly' };
  if (route === '/jobs') return { priority: '0.7', changefreq: 'monthly' };
  // Product/feature pages and pricing.
  return { priority: '0.8', changefreq: 'monthly' };
}

// Pulls the FAQ question/answer pairs out of a page's rendered HTML so we can
// emit FAQPage structured data that exactly mirrors the visible content (a
// Google requirement). Every FAQ section renders the same shape regardless of
// route: <details class="*-faq__item"> with the question in <summary><span> and
// the answer in <p class="*-faq__answer">.
function extractFaq(rootHtml: string): { q: string; a: string }[] {
  const doc = new HappyWindow().document;
  // happy-dom mis-parses <style> blocks nested inside inline SVGs (e.g. the
  // header logo) and silently drops everything after them, which made every
  // FAQ invisible to this extractor. Styles carry no FAQ content — strip them.
  doc.body.innerHTML = rootHtml.replace(/<style[^>]*>[\s\S]*?<\/style>/g, '');
  const items: { q: string; a: string }[] = [];
  // Feature pages: <details class="*-faq__item"> with <summary><span> + .faq__answer.
  for (const el of doc.querySelectorAll('details[class*="faq__item"]')) {
    const q =
      el
        .querySelector('summary span')
        ?.textContent?.replace(/\s+/g, ' ')
        .trim() ?? '';
    const a =
      el
        .querySelector('[class*="faq__answer"]')
        ?.textContent?.replace(/\s+/g, ' ')
        .trim() ?? '';
    if (q && a) items.push({ q, a });
  }
  // Blog posts: <div class="mvn-faq"> with alternating <h3> question + <p> answer.
  for (const faq of doc.querySelectorAll('.mvn-faq')) {
    for (const heading of faq.querySelectorAll('h3')) {
      const q = heading.textContent?.replace(/\s+/g, ' ').trim() ?? '';
      const parts: string[] = [];
      let sibling = heading.nextElementSibling;
      while (sibling && sibling.tagName === 'P') {
        parts.push(sibling.textContent?.replace(/\s+/g, ' ').trim() ?? '');
        sibling = sibling.nextElementSibling;
      }
      const a = parts.filter(Boolean).join(' ');
      if (q && a) items.push({ q, a });
    }
  }
  return items;
}

// A BreadcrumbList for a route, reinforcing site structure so Google can show a
// hierarchy (and is more likely to surface sitelinks). Returns null for the
// homepage, where a single-item trail adds nothing.
function buildBreadcrumb(route: string, seo: PageSeo): object | null {
  if (route === '/') return null;

  const trail: { name: string; url: string }[] = [
    { name: 'Home', url: `${BASE_URL}/` },
  ];

  if (/^\/posts\/.+$/.test(route)) {
    trail.push({ name: 'Blog', url: `${BASE_URL}/posts` });
    trail.push({ name: seo.title, url: canonicalUrl(seo.path) });
  } else if (route === '/partners/terms') {
    trail.push({
      name: ROUTE_LABELS['/partners'],
      url: `${BASE_URL}/partners`,
    });
    trail.push({ name: ROUTE_LABELS[route], url: canonicalUrl(seo.path) });
  } else {
    trail.push({
      name: ROUTE_LABELS[route] ?? seo.title,
      url: canonicalUrl(seo.path),
    });
  }

  return {
    '@context': 'https://schema.org',
    '@type': 'BreadcrumbList',
    itemListElement: trail.map((entry, index) => ({
      '@type': 'ListItem',
      position: index + 1,
      name: entry.name,
      item: entry.url,
    })),
  };
}

function buildJsonLd(route: string, seo: PageSeo, rootHtml: string): string[] {
  const blocks: object[] = [];
  if (route === '/') {
    blocks.push({
      '@context': 'https://schema.org',
      '@type': 'Organization',
      name: 'Macro',
      url: `${BASE_URL}/`,
      logo: `${BASE_URL}/logo.png`,
      sameAs: [
        'https://x.com/macrodotcom',
        'https://github.com/macro-inc/macro',
        'https://www.linkedin.com/company/macrocom',
        'https://www.instagram.com/macrodotcom/',
        'https://www.youtube.com/channel/UCcn-1WTGff0X_RscGVtwljQ',
      ],
    });
    blocks.push({
      '@context': 'https://schema.org',
      '@type': 'WebSite',
      name: 'Macro',
      url: `${BASE_URL}/`,
    });
    blocks.push({
      '@context': 'https://schema.org',
      '@type': 'SoftwareApplication',
      name: 'Macro',
      url: `${BASE_URL}/`,
      applicationCategory: 'BusinessApplication',
      operatingSystem: 'macOS, Windows, Web',
      description: seo.description,
      offers: {
        '@type': 'Offer',
        price: '0',
        priceCurrency: 'USD',
      },
      publisher: {
        '@type': 'Organization',
        name: 'Macro',
        url: `${BASE_URL}/`,
      },
    });
  }
  if (seo.type === 'article') {
    blocks.push({
      '@context': 'https://schema.org',
      '@type': 'BlogPosting',
      headline: seo.title,
      description: seo.description,
      url: canonicalUrl(seo.path),
      mainEntityOfPage: { '@type': 'WebPage', '@id': canonicalUrl(seo.path) },
      ...(seo.image ? { image: seo.image } : {}),
      ...(seo.publishedTime
        ? {
            datePublished: seo.publishedTime,
            dateModified: seo.modifiedTime ?? seo.publishedTime,
          }
        : {}),
      ...(seo.author
        ? { author: { '@type': 'Person', name: seo.author } }
        : {}),
      publisher: {
        '@type': 'Organization',
        name: 'Macro',
        url: `${BASE_URL}/`,
      },
    });
  }
  const featureName = FEATURE_APPS[route];
  if (featureName) {
    blocks.push({
      '@context': 'https://schema.org',
      '@type': 'SoftwareApplication',
      name: featureName,
      url: canonicalUrl(seo.path),
      applicationCategory: 'BusinessApplication',
      operatingSystem: 'macOS, Windows, Web',
      description: seo.description,
      offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
      isPartOf: {
        '@type': 'SoftwareApplication',
        name: 'Macro',
        url: `${BASE_URL}/`,
      },
      publisher: {
        '@type': 'Organization',
        name: 'Macro',
        url: `${BASE_URL}/`,
      },
    });
  }
  const faq = extractFaq(rootHtml);
  if (faq.length > 0) {
    blocks.push({
      '@context': 'https://schema.org',
      '@type': 'FAQPage',
      mainEntity: faq.map((item) => ({
        '@type': 'Question',
        name: item.q,
        acceptedAnswer: { '@type': 'Answer', text: item.a },
      })),
    });
  }
  const breadcrumb = buildBreadcrumb(route, seo);
  if (breadcrumb) blocks.push(breadcrumb);
  return blocks.map(
    (block) =>
      `<script type="application/ld+json">${JSON.stringify(block)}</script>`
  );
}

function buildHtml(
  template: string,
  manifest: Manifest,
  route: string,
  rootHtml: string,
  seo: PageSeo
): string {
  // Replace the template's default SEO tags with the route's own.
  let html = template
    .replace(/[ \t]*<title>.*?<\/title>\n?/s, '')
    .replace(/[ \t]*<(?:meta|link)\s[^>]*data-seo[^>]*>\n?/g, '');

  // Bake the theme into the head, keeping charset ahead of large attributes.
  // Runtime theme changes still take precedence through <html>'s inline style.
  html = html.replace(
    '</head>',
    `<style>:root{${themeHtmlStyle()}}</style></head>`
  );

  // Keep charset within the first 1024 bytes, then inline first-paint CSS so the page
  // renders as the HTML streams rather than after a round-trip for the
  // render-blocking bundle. Placed first, so the bundle still wins on conflicts.
  html = html.replace(
    /<meta charset="[^"]+"\s*\/?>/i,
    (charset) =>
      `${charset}\n    <style id="critical-css">${criticalCss()}</style>`
  );

  // The prerendered HTML plus the critical CSS above is a complete first paint,
  // so the bundle no longer gates rendering — only interactivity. Yielding
  // bandwidth lets the document and fonts finish first on slow connections.
  html = html.replace(
    /<script type="module"(?![^>]*fetchpriority)/,
    '<script type="module" fetchpriority="low"'
  );

  const headParts = buildSeoTagsHtml(seo);
  const moduleKey = ROUTE_MODULES.find(([pattern]) => pattern.test(route))?.[1];
  if (moduleKey) {
    const { js, css } = collectChunkAssets(manifest, moduleKey);
    for (const file of css) {
      if (!html.includes(file)) {
        headParts.push(`<link rel="stylesheet" crossorigin href="/${file}">`);
      }
    }
    for (const file of js) {
      if (!html.includes(file)) {
        headParts.push(
          `<link rel="modulepreload" crossorigin href="/${file}">`
        );
      }
    }
  }
  headParts.push(...buildJsonLd(route, seo, rootHtml));
  html = html.replace('</head>', `    ${headParts.join('\n    ')}\n  </head>`);

  // renderToStringAsync appends hydration-data scripts (self.$R/_$HY) after
  // suspended boundaries; the client re-renders instead of hydrating, so they
  // are dead weight that throws on load. The app itself renders no <script>.
  const cleanRoot = rootHtml.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, '');

  const rootOpen = '<div id="root">';
  if (!html.includes(`${rootOpen}</div>`)) {
    throw new Error('Could not find empty #root in the built index.html');
  }
  return html.replace(`${rootOpen}</div>`, `${rootOpen}${cleanRoot}</div>`);
}

function outputPathFor(route: string): string {
  return route === '/'
    ? path.join(DIST_DIR, 'index.html')
    : path.join(DIST_DIR, route.slice(1), 'index.html');
}

function writeSitemapAndRobots(
  rendered: Array<{ route: string; seo: PageSeo }>
): void {
  const urls = rendered
    // noindex pages (signup-flow steps) are prerendered but never advertised.
    .filter(({ seo }) => !seo.noindex)
    .map(({ route, seo }) => {
      const lastmod = seo.modifiedTime ?? seo.publishedTime ?? BUILD_DATE;
      const { priority, changefreq } = sitemapHints(route);
      return `  <url><loc>${canonicalUrl(route)}</loc><lastmod>${lastmod}</lastmod><changefreq>${changefreq}</changefreq><priority>${priority}</priority></url>`;
    })
    .join('\n');
  fs.writeFileSync(
    path.join(DIST_DIR, 'sitemap.xml'),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls}\n</urlset>\n`
  );
  // Keep non-production deployments (dev.macro.com) out of search indexes.
  const rules =
    BASE_URL === 'https://macro.com'
      ? 'User-agent: *\nAllow: /\nDisallow: /test\nDisallow: /app'
      : 'User-agent: *\nDisallow: /';
  fs.writeFileSync(
    path.join(DIST_DIR, 'robots.txt'),
    `${rules}\n\nSitemap: ${BASE_URL}/sitemap.xml\n`
  );
}

const JOURNEY_SEO: PageSeo = {
  title: 'Macro — The unified workspace for your company.',
  description:
    'Email, messages, tasks, and agents in one inbox. CRDT documents with live agent edits, workspace search and memory, and a CRM built from your email.',
  path: '/',
};

async function main(): Promise<void> {
  const templatePath = path.join(DIST_DIR, 'index.html');
  const manifestPath = path.join(DIST_DIR, '.vite/manifest.json');
  if (!fs.existsSync(templatePath) || !fs.existsSync(manifestPath)) {
    throw new Error('dist/ is incomplete — run `vite build` first');
  }
  const template = fs.readFileSync(templatePath, 'utf-8');
  const manifest: Manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf-8'));

  const routes = [...STATIC_ROUTES, ...postRoutes, ...documentationRoutes];
  const rendered: Array<{ route: string; seo: PageSeo; html: string }> = [];

  for (const route of routes) {
    const { html, seo } = await renderPage(route);
    if (!seo) {
      throw new Error(
        `Route ${route} did not call setPageSeo() during render — add it to the route component`
      );
    }
    if (!html.trim()) throw new Error(`Route ${route} rendered no HTML`);
    rendered.push({ route, seo, html });
    console.log(
      `[prerender] ${route} ok (${(html.length / 1024).toFixed(0)} KB)`
    );
  }

  // Write after rendering everything: '/' replaces dist/index.html, which is
  // also the template.
  for (const { route, seo, html } of rendered) {
    const outPath = outputPathFor(route);
    fs.mkdirSync(path.dirname(outPath), { recursive: true });
    fs.writeFileSync(outPath, buildHtml(template, manifest, route, html, seo));
  }
  // Static-host fallback; the CDN and local servers issue the actual HTTP 308.
  for (const [source, destination] of Object.entries(redirects)) {
    const out = source.endsWith('.md')
      ? path.join(DIST_DIR, source.slice(1))
      : outputPathFor(source);
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(
      out,
      `<!doctype html><html><head><meta name="robots" content="noindex"><link rel="canonical" href="${BASE_URL}${destination}"><title>Page moved</title><script>location.replace(${JSON.stringify(destination)}+location.search+location.hash)</script></head><body><a href="${destination}">Continue to the page</a></body></html>`
    );
  }
  // Static-host fallback for installer links; the CDN issues a 302.
  for (const [source, destination] of Object.entries(downloadRedirects)) {
    const out = outputPathFor(source);
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(
      out,
      `<!doctype html><html><head><meta name="robots" content="noindex"><title>Downloading Macro</title><script>location.replace(${JSON.stringify(destination)})</script></head><body><a href="${destination}">Download Macro</a></body></html>`
    );
  }
  const homepage = await renderHomepage();
  fs.writeFileSync(
    path.join(DIST_DIR, 'index.html'),
    buildHtml(template, manifest, '/', homepage.html, JOURNEY_SEO)
      .replace('<div id="root"', '<div id="root" data-hydrate-homepage')
      .replace('</head>', `${homepage.hydration}</head>`)
  );
  writeSitemapAndRobots([{ route: '/', seo: JOURNEY_SEO }, ...rendered]);

  console.log(
    `[prerender] Wrote ${rendered.length} pages + sitemap.xml + robots.txt`
  );
}

await main();

// Keep the homepage and resumable signup flow distinct for crawlers.
const journeyTemplate = fs.readFileSync(
  path.join(DIST_DIR, 'start.html'),
  'utf8'
);
function journeyHtml(seo: PageSeo, structuredData: string[] = []): string {
  return journeyTemplate.replace(/<title>.*?<\/title>/, () =>
    [...buildSeoTagsHtml(seo), ...structuredData].join('\n')
  );
}
const start = journeyHtml({
  ...JOURNEY_SEO,
  path: '/start',
  title: 'Get started with Macro',
  noindex: true,
});
fs.mkdirSync(path.join(DIST_DIR, 'start'), { recursive: true });
fs.writeFileSync(path.join(DIST_DIR, 'start/index.html'), start);
fs.writeFileSync(path.join(DIST_DIR, 'start.html'), start);
await verifyHomepage(DIST_DIR);
