import { readFileSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';
import type {} from '../viewer/main';

const imagePixel = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aL1sAAAAASUVORK5CYII=',
  'base64'
);

/** Static-content checks share mounting; lifecycle tests below control their own renderer. */
async function mountHtml(
  page: Page,
  id: string,
  html: string,
  options: { theme?: 'light' | 'dark'; style?: Record<string, string> } = {}
) {
  await page.evaluate(
    ({ id, html, options }) => {
      const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
      const host = document.createElement('div');
      host.id = id;
      for (const [name, value] of Object.entries(options.style ?? {}))
        host.style.setProperty(name, value);
      document.body.append(host);
      mountEmailBody(host, prepareEmailBody({ html }), {
        theme: themes[options.theme ?? 'light'],
        adaptColors: false,
        normalizeFonts: false,
      });
    },
    { id, html, options }
  );
  return page.locator(`#${id}`);
}

test.beforeEach(async ({ page }) => {
  await page.goto('/');
});

test('preserves CSS recovery and native variable cascade and fallbacks', async ({
  page,
}) => {
  const host = await mountHtml(
    page,
    'css-compat',
    '<style>.preheader{display:none;color:red !}.message{--tone:green;color:var(--tone,red);padding:var(--gap,5px);font-size:32px}.fallback{color:var(--missing,#dd1111);background:var(--image)}</style><div class="preheader">Hidden preview</div><div class="message"><p>Inherited green</p><p class="fallback">Fallback red</p></div><map name="offer"><area shape="rect" coords="0,0,20,20" href="//example.com/accept"></map><p>Image map footer</p>',
    { style: { '--gap': '9px' } }
  );
  await expect(host.locator('.preheader')).toBeHidden();
  await expect(host.locator('.message')).toHaveCSS('font-size', '32px');
  await expect(host.locator('.message')).toHaveCSS('padding', '9px');
  await expect(host.getByText('Inherited green')).toHaveCSS(
    'color',
    'rgb(0, 128, 0)'
  );
  await expect(host.locator('.fallback')).toHaveCSS(
    'color',
    'rgb(221, 17, 17)'
  );
  await expect(host.locator('.fallback')).toHaveCSS('background-image', 'none');
  await expect(host.locator('area')).toHaveAttribute(
    'href',
    'https://example.com/accept'
  );
  await expect(host.locator('area')).toHaveAttribute('target', '_blank');
  await expect(host.locator('area')).toHaveAttribute(
    'rel',
    'noopener noreferrer'
  );
});

test('loads protocol-relative images and retains protocol-relative navigation', async ({
  page,
}) => {
  await page.route('https://renderer.invalid/image', (route) =>
    route.fulfill({
      contentType: 'image/png',
      body: imagePixel,
    })
  );
  const host = await mountHtml(
    page,
    'url-compat',
    '<img src="//renderer.invalid/image"><a href="//example.com/open">Open</a>'
  );
  await expect
    .poll(() =>
      host
        .locator('img')
        .evaluate((image) => (image as HTMLImageElement).naturalWidth)
    )
    .toBe(1);
  await expect(host.locator('a')).toHaveAttribute(
    'href',
    'https://example.com/open'
  );
});

test('preserves namespace, layer and scope styling in the browser', async ({
  page,
}) => {
  const host = await mountHtml(
    page,
    'grouped-css',
    '<style>@namespace h url(http://www.w3.org/1999/xhtml);@layer email{@scope (.group){h|p{color:red;font-size:32px}}}</style><div class="group"><p>Styled inside scope</p></div><p>Outside scope</p>'
  );
  await expect(host.getByText('Styled inside scope')).toHaveCSS(
    'color',
    'rgb(255, 0, 0)'
  );
  await expect(host.getByText('Styled inside scope')).toHaveCSS(
    'font-size',
    '32px'
  );
  await expect(host.getByText('Outside scope')).toHaveCSS(
    'color',
    'rgb(0, 0, 0)'
  );
});

test('sender color-scheme rules follow the app theme, not the OS', async ({
  page,
}) => {
  const html =
    '<head><style>@media(prefers-color-scheme:dark){.wrap{background-color:#111}.head{color:red}}@media screen{@media(prefers-color-scheme:dark){.nested{color:green}}}@media(prefers-color-scheme:light){.light{color:purple}}</style></head><body><style>@media(prefers-color-scheme:dark){.body{color:blue}}</style><div class="wrap"><p class="head">Head</p><p class="nested">Nested</p><p class="body">Body</p><p class="light">Light</p></div></body>';
  await page.emulateMedia({ colorScheme: 'dark' });
  const light = await mountHtml(page, 'light-app', html, { theme: 'light' });
  for (const text of ['Head', 'Nested', 'Body'])
    await expect(light.getByText(text, { exact: true })).toHaveCSS(
      'color',
      'rgb(0, 0, 0)'
    );
  await expect(light.getByText('Light', { exact: true })).toHaveCSS(
    'color',
    'rgb(128, 0, 128)'
  );

  await page.emulateMedia({ colorScheme: 'light' });
  const dark = await mountHtml(page, 'dark-app', html, { theme: 'dark' });
  await expect(dark.getByText('Head', { exact: true })).toHaveCSS(
    'color',
    'rgb(255, 0, 0)'
  );
  await expect(dark.getByText('Nested', { exact: true })).toHaveCSS(
    'color',
    'rgb(0, 128, 0)'
  );
  await expect(dark.getByText('Body', { exact: true })).toHaveCSS(
    'color',
    'rgb(0, 0, 255)'
  );
  await expect(dark.getByText('Light', { exact: true })).not.toHaveCSS(
    'color',
    'rgb(128, 0, 128)'
  );
});

test('an email with its own dark design keeps it in a dark theme, off the white panel', async ({
  page,
}) => {
  const html =
    '<style>@media (prefers-color-scheme: dark){.canvas{background-color:#121212 !important}.copy{color:#eeeeee !important}}</style><table class="canvas" bgcolor="#ffffff"><tr><td><p class="copy" style="color:#222222">Designed for dark</p><p id="plain" style="color:#333333">Left as sent</p></td></tr></table>';
  const results = await page.evaluate(async (html) => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const read = async (theme: 'light' | 'dark', adaptColors: boolean) => {
      const host = document.createElement('div');
      document.body.append(host);
      const renderer = mountEmailBody(host, prepareEmailBody({ html }), {
        theme: themes[theme],
        adaptColors,
        normalizeFonts: false,
      });
      await new Promise(requestAnimationFrame);
      const root = host.shadowRoot!;
      const style = (selector: string) =>
        getComputedStyle(root.querySelector(selector)!);
      const result = {
        panel: (root.lastElementChild as HTMLElement).style.backgroundColor,
        canvas: style('.canvas').backgroundColor,
        copy: style('.copy').color,
        plain: style('#plain').color,
      };
      renderer.dispose();
      host.remove();
      return result;
    };
    return {
      darkPanel: await read('dark', false),
      darkAdapted: await read('dark', true),
      lightPanel: await read('light', false),
    };
  }, html);
  for (const dark of [results.darkPanel, results.darkAdapted])
    expect(dark).toEqual({
      panel: '',
      canvas: 'rgb(18, 18, 18)',
      copy: 'rgb(238, 238, 238)',
      plain: 'rgb(51, 51, 51)',
    });
  expect(results.lightPanel).toEqual({
    panel: 'white',
    canvas: 'rgb(255, 255, 255)',
    copy: 'rgb(34, 34, 34)',
    plain: 'rgb(51, 51, 51)',
  });
});

test('a reply signed with a table follows the theme; a designed email keeps the white panel', async ({
  page,
}) => {
  const card =
    '<table cellpadding="0"><tr><td id="cell" bgcolor="#ffffff"><img src="cid:logo" width="80"></td><td><b id="name" style="color:#1f5fa8">Alex Example</b><br><a href="https://example.com" style="color:#1f5fa8">example.com</a></td></tr></table>';
  const reply =
    '<p id="body" style="color:#000000">Thanks, see you Friday.</p>';
  const emails = {
    outlook: `${reply}<div id="Signature">${card}</div>`,
    unmarked: `${reply}<div><br></div><div>${card}</div>`,
    newsletter: `<table id="cell" width="600" bgcolor="#ffffff"><tr><td><p id="body">Monthly update</p></td></tr></table>`,
    styled: `<style>.card{width:600px}</style><p id="body">View online</p><table id="cell" class="card"><tr><td>Receipt</td></tr></table>`,
  };
  const results = await page.evaluate((emails) => {
    const { prepareEmailBody, mountEmailBody, hasLayoutTable, themes } =
      window.emailRenderer;
    return Object.fromEntries(
      Object.entries(emails).map(([name, html]) => {
        const body = prepareEmailBody({ html }, { showQuotedContent: true });
        const host = document.createElement('div');
        document.body.append(host);
        const renderer = mountEmailBody(host, body, {
          theme: themes.dark,
          adaptColors: !body.hasTable,
          normalizeFonts: false,
        });
        const root = host.shadowRoot!;
        const result = {
          hasTable: body.hasTable,
          browserHasTable: hasLayoutTable(
            new DOMParser().parseFromString(html, 'text/html')
          ),
          panel: (root.lastElementChild as HTMLElement).style.backgroundColor,
          cell: getComputedStyle(root.querySelector('#cell')!).backgroundColor,
          body: getComputedStyle(root.querySelector('#body')!).color,
        };
        renderer.dispose();
        host.remove();
        return [name, result];
      })
    );
  }, emails);
  for (const name of ['outlook', 'unmarked'])
    expect(results[name]).toEqual({
      hasTable: false,
      browserHasTable: false,
      panel: '',
      cell: 'rgba(0, 0, 0, 0)',
      body: 'oklch(0.9 0 0)',
    });
  expect(results.styled).toEqual({
    hasTable: true,
    browserHasTable: true,
    panel: 'white',
    cell: 'rgba(0, 0, 0, 0)',
    body: 'rgb(0, 0, 0)',
  });
  expect(results.newsletter).toEqual({
    hasTable: true,
    browserHasTable: true,
    panel: 'white',
    cell: 'rgb(255, 255, 255)',
    body: 'rgb(0, 0, 0)',
  });
});

test('selected text on the white panel uses the system highlight, not the host tint', async ({
  page,
}) => {
  const html =
    '<table><tr><td><p>Your verification code is <b>482913</b></p></td></tr></table>';
  const results = await page.evaluate((html) => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const tint = document.createElement('style');
    tint.textContent =
      ':root::selection{background-color:rgb(255 255 255 / 0.1)}';
    document.head.append(tint);
    const system = document.createElement('div');
    system.style.backgroundColor = 'Highlight';
    system.style.color = 'HighlightText';
    document.body.append(system);
    const read = (adaptColors: boolean) => {
      const host = document.createElement('div');
      document.body.append(host);
      const renderer = mountEmailBody(host, prepareEmailBody({ html }), {
        theme: themes.dark,
        adaptColors,
        normalizeFonts: false,
      });
      const selection = getComputedStyle(
        host.shadowRoot!.querySelector('b')!,
        '::selection'
      );
      const result = {
        background: selection.backgroundColor,
        color: selection.color,
      };
      renderer.dispose();
      host.remove();
      return result;
    };
    return {
      system: {
        background: getComputedStyle(system).backgroundColor,
        color: getComputedStyle(system).color,
      },
      tint: getComputedStyle(document.body, '::selection').backgroundColor,
      panel: read(false),
      adapted: read(true),
    };
  }, html);
  expect(results.tint).not.toBe(results.system.background);
  expect(results.panel).toEqual(results.system);
  expect(results.adapted.background).toBe(results.tint);
});

test('keeps custom-property names consistent with selectors and container queries', async ({
  page,
}) => {
  const host = await mountHtml(
    page,
    'variable-names',
    '<style>[style*="--tone"] p{color:var(--tone)}@container style(--tone:red){p{font-size:32px}}</style><div style="--tone:red"><p>Variable styled text</p></div>'
  );
  const text = host.getByText('Variable styled text');
  await expect(text).toHaveCSS('color', 'rgb(255, 0, 0)');
  await expect(text).toHaveCSS('font-size', '32px');
});

test('allows image-set backgrounds explicitly and blocks strings expanded by CSS functions', async ({
  page,
}) => {
  const requests: string[] = [];
  await page.route('https://renderer.invalid/**', async (route) => {
    requests.push(route.request().url());
    await route.fulfill({
      contentType: 'image/png',
      body: imagePixel,
    });
  });
  await page.evaluate(() => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    for (const remote of ['allow', 'block'] as const) {
      const host = document.createElement('div');
      host.id = `image-set-${remote}`;
      document.body.append(host);
      const html = `<div style="--source:'https://renderer.invalid/${remote}-variable';background:image-set(var(--source) 1x)">Variable image</div><div style="background:image-set(env(no-such-environment,'https://renderer.invalid/${remote}-environment') 1x)">Environment image</div><div style="background:image-set('https://renderer.invalid/${remote}-direct' 1x)">Direct image</div>`;
      mountEmailBody(host, prepareEmailBody({ html }, { images: { remote } }), {
        theme: themes.light,
        adaptColors: false,
        normalizeFonts: false,
      });
    }
  });
  await expect
    .poll(() => requests.filter((url) => url.includes('/allow-')).length)
    .toBe(3);
  for (const label of ['Variable image', 'Environment image', 'Direct image'])
    await expect(page.locator('#image-set-block').getByText(label)).toHaveCSS(
      'background-image',
      'none'
    );
  expect(requests.filter((url) => url.includes('/block-'))).toEqual([]);
});

test('adapts text, links and status backgrounds after delayed attachment, exactly once', async ({
  page,
}) => {
  await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    host.id = 'delayed-host';
    host.style.width = '600px';
    mountEmailBody(
      host,
      prepareEmailBody({
        html: '<div id="status" style="background-color:#fef7e0;color:#3c1e0a">A guest has accepted this invitation.</div><p id="details" style="color:#3c4043">When: Thursday at 7pm</p><a href="https://example.com">View all guest info</a>',
      }),
      { theme: themes.dark, adaptColors: true, normalizeFonts: false }
    );
    // Solid may construct a body before its parent/Suspense inserts the host.
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    document.body.append(host);
  });
  const host = page.locator('#delayed-host');
  await expect(host.locator('#status')).toHaveCSS(
    'background-color',
    'rgba(0, 0, 0, 0)'
  );
  await expect(host.locator('#details')).toHaveAttribute('style', /oklch/);
  await expect(host.locator('a')).toHaveCSS('color', 'oklch(0.75 0.15 250)');
  const styles = () =>
    host.evaluate((element) => element.shadowRoot!.innerHTML);
  const adapted = await styles();
  await host.evaluate((element) => {
    element.style.width = '400px';
  });
  await expect(host).toHaveCSS('width', '400px');
  await page.evaluate(() => new Promise(requestAnimationFrame));
  expect(await styles()).toEqual(adapted);
});

test('prepares colors without waiting for an animation frame', async ({
  page,
}) => {
  const color = await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const originalFrame = window.requestAnimationFrame;
    window.requestAnimationFrame = () => 0;
    const host = document.createElement('div');
    document.body.append(host);
    const renderer = mountEmailBody(
      host,
      prepareEmailBody({ html: '<a href="https://example.com">iOS</a>' }),
      { theme: themes.dark, adaptColors: true, normalizeFonts: false }
    );
    try {
      await Promise.resolve();
      return getComputedStyle(host.shadowRoot!.querySelector('a')!).color;
    } finally {
      renderer.dispose();
      host.remove();
      window.requestAnimationFrame = originalFrame;
    }
  });
  expect(color).toBe('oklch(0.75 0.15 250)');
});

test('blocked resource policy prevents real requests from escaped CSS URL functions', async ({
  page,
}) => {
  const remote: string[] = [];
  page.on('request', (request) => {
    if (request.url().includes('renderer.invalid')) remote.push(request.url());
  });
  await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    document.body.append(host);
    const body = prepareEmailBody(
      {
        html: '<style>p{background:u\\72l("https://renderer.invalid/style")}</style><p style="background:u\\72l(\'https://renderer.invalid/inline\')">Text</p>',
      },
      { images: { remote: 'block' } }
    );
    const renderer = mountEmailBody(host, body, {
      theme: themes.light,
      adaptColors: false,
      normalizeFonts: false,
    });
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    renderer.dispose();
  });
  expect(remote).toEqual([]);
});

test('shadow isolation, link safety, literal plaintext and quote expansion use production preparation', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    document.body.append(host);
    const options = {
      theme: themes.light,
      adaptColors: false,
      normalizeFonts: false,
    };
    const input = {
      html: '<style>body{color:red}</style><p>Hello <a href="https://example.com">Link</a></p><div class="macro_quote">Quoted</div>',
    };
    const prepared = prepareEmailBody(input);
    const renderer = mountEmailBody(host, prepared, options);
    const shortText = host.shadowRoot!.textContent;
    const link = host.shadowRoot!.querySelector('a')!;
    const linkPolicy = { target: link.target, rel: link.rel };
    renderer.update(
      prepareEmailBody(input, { showQuotedContent: true }),
      options
    );
    const fullText = host.shadowRoot!.textContent;
    renderer.update(
      prepareEmailBody({ text: '<b>Literal</b>\n**Markdown**' }),
      options
    );
    const plain = host.shadowRoot!.querySelector('div')!.textContent;
    const outerColor = getComputedStyle(document.body).color;
    renderer.dispose();
    renderer.dispose();
    return {
      shortText,
      fullText,
      linkPolicy,
      plain,
      outerColor,
      remaining: host.shadowRoot!.childNodes.length,
    };
  });
  expect(result.shortText).not.toContain('Quoted');
  expect(result.fullText).toContain('Quoted');
  expect(result.linkPolicy).toEqual({
    target: '_blank',
    rel: 'noopener noreferrer',
  });
  expect(result.plain).toBe('<b>Literal</b>\n**Markdown**');
  expect(result.outerColor).not.toBe('rgb(255, 0, 0)');
  expect(result.remaining).toBe(0);
});

test('wraps readable text while reserving horizontal scroll for atomic layouts', async ({
  page,
}) => {
  const metrics = await page.evaluate(() => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    host.style.width = '240px';
    document.body.append(host);
    mountEmailBody(
      host,
      prepareEmailBody(
        {
          html: `<p>${'Readable prose wraps at spaces. '.repeat(20)}</p><pre>${'unbroken-code-token-'.repeat(30)}</pre><blockquote><p>${'Quoted text stays inside the pane. '.repeat(20)}</p></blockquote><div class="macro-email-signature">${'long-signature-token-'.repeat(30)}</div>`,
        },
        { showQuotedContent: true }
      ),
      { theme: themes.light, adaptColors: false, normalizeFonts: false }
    );
    const content = host.shadowRoot?.querySelector('div');
    const prose = content?.querySelector('p');
    const pre = content?.querySelector('pre');
    const signature = content?.querySelector('.macro-email-signature');
    const quote = content?.querySelector('blockquote');
    if (
      !(content instanceof HTMLElement) ||
      !(prose instanceof HTMLElement) ||
      !(pre instanceof HTMLElement) ||
      !(signature instanceof HTMLElement) ||
      !(quote instanceof HTMLElement)
    ) {
      throw new Error('expected readable email elements');
    }
    return {
      hostWidth: host.clientWidth,
      contentWidth: content.scrollWidth,
      proseWidth: prose.scrollWidth,
      preWidth: pre.scrollWidth,
      signatureWidth: signature.scrollWidth,
      quoteWidth: quote.scrollWidth,
      zoom: getComputedStyle(content).zoom,
      overflowX: getComputedStyle(content).overflowX,
    };
  });
  expect(metrics.hostWidth).toBe(240);
  expect(metrics.zoom).toBe('1');
  expect(metrics.overflowX).toBe('visible');
  for (const width of [
    metrics.contentWidth,
    metrics.proseWidth,
    metrics.preWidth,
    metrics.signatureWidth,
    metrics.quoteWidth,
  ]) {
    expect(width).toBeLessThanOrEqual(metrics.hostWidth);
  }
});

test('scrolls wide content at native size and hides collapsed images', async ({
  page,
}) => {
  await page.evaluate(() => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    host.id = 'resize-host';
    host.style.width = '360px';
    document.body.append(host);
    const renderer = mountEmailBody(
      host,
      prepareEmailBody({
        html: '<table width="1000"><tr><td>Wide</td></tr></table><img src="cid:a">',
      }),
      { theme: themes.light, adaptColors: false, normalizeFonts: false }
    );
    host.addEventListener('collapse', () => renderer.setExpanded(false));
  });
  const content = page.locator('#resize-host > div');
  await expect(content).toHaveCSS('zoom', '1');
  await expect(content).toHaveCSS('overflow-x', 'auto');
  await page.locator('#resize-host').evaluate((host) => {
    (host as HTMLElement).style.width = '1200px';
  });
  await expect(content).toHaveCSS('overflow-x', 'visible');
  await page.locator('#resize-host').dispatchEvent('collapse');
  await expect(content).toHaveCSS('overflow-x', 'hidden');
  await expect(content).toHaveCSS('overflow-y', 'hidden');
  await expect(page.locator('#resize-host img')).toHaveCSS('display', 'none');
});

test('reflows designed email wider than a phone to its width at the sender type size', async ({
  page,
}) => {
  const fixtures = [
    'phone-job-notification',
    'phone-table-signature',
    'phone-newsletter',
    'phone-receipt',
  ].map(
    (name) =>
      JSON.parse(
        readFileSync(
          new URL(`./fixtures/${name}.json`, import.meta.url),
          'utf8'
        )
      ) as { name: string; html: string }
  );
  // The app's sanitizer drops `data:` sources, which leaves a sized image
  // showing only its alt text.
  const newsletter = fixtures.find(({ name }) => name === 'phone-newsletter');
  if (!newsletter) throw new Error('expected the newsletter fixture');
  fixtures.push({
    name: 'phone-newsletter-without-sources',
    html: newsletter.html.replace(/ src="data:[^"]*"/g, ''),
  });
  const fits =
    '<table width="100%" style="max-width:600px"><tr><td style="white-space:nowrap">Fits a phone</td></tr></table>';
  await page.evaluate(
    ({ fixtures, fits }) => {
      const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
      for (const { name, html } of [...fixtures, { name: 'fits', html: fits }])
        for (const reflowWideContent of [true, false]) {
          const host = document.createElement('div');
          host.id = `${name}-${reflowWideContent ? 'reflow' : 'native'}`;
          host.style.width = '358px';
          document.body.append(host);
          mountEmailBody(host, prepareEmailBody({ html }), {
            theme: themes.light,
            adaptColors: false,
            normalizeFonts: false,
            reflowWideContent,
          });
        }
    },
    { fixtures, fits }
  );
  const layout = (id: string) =>
    page.locator(`#${id}`).evaluate((host) => {
      const content = host.shadowRoot?.querySelector('div');
      if (!content) throw new Error('expected mounted content');
      return {
        hostWidth: host.clientWidth,
        contentWidth: content.scrollWidth,
        reflowed: content.dataset.macroReflow !== undefined,
        overflowX: getComputedStyle(content).overflowX,
        fontSizes: [...content.querySelectorAll('*')].map(
          (element) => getComputedStyle(element).fontSize
        ),
      };
    });

  for (const { name } of fixtures) {
    await expect
      .poll(async () => (await layout(`${name}-reflow`)).contentWidth)
      .toBeLessThanOrEqual(358);
    const reflowed = await layout(`${name}-reflow`);
    const native = await layout(`${name}-native`);
    expect(reflowed.reflowed).toBe(true);
    expect(reflowed.overflowX).toBe('visible');
    expect(native.contentWidth).toBeGreaterThan(358);
    expect(native.overflowX).toBe('auto');
    expect(reflowed.fontSizes).toEqual(native.fontSizes);
  }
  expect((await layout('fits-reflow')).reflowed).toBe(false);

  // A reflow keeps what the sender sized to fit: prices whole on one line,
  // a full-width band and divider full width, a card at its own max-width.
  const receipt = await page
    .locator('#phone-receipt-reflow')
    .evaluate((host) => {
      const content = host.shadowRoot?.querySelector('div');
      if (!content) throw new Error('expected mounted content');
      const lines = (cell: Element) => {
        const range = document.createRange();
        range.selectNodeContents(cell);
        const tops = [...range.getClientRects()].map((rect) =>
          Math.round(rect.top)
        );
        return new Set(tops).size;
      };
      const width = (element: Element) => element.getBoundingClientRect().width;
      const button = [...content.querySelectorAll('a')].find(
        (link) => link.textContent === 'Track package'
      );
      if (!button) throw new Error('expected the receipt button');
      return {
        priceLines: [...content.querySelectorAll('td')]
          .filter((cell) => /^\$[\d,.]+$/.test(cell.textContent?.trim() ?? ''))
          .map(lines),
        fluidWidths: [...content.querySelectorAll('table')]
          .filter((table) => table.style.width === '100%')
          .map(width),
        buttonWidth: width(button),
      };
    });
  expect(receipt.priceLines).toEqual([1, 1, 1, 1]);
  expect(receipt.fluidWidths).toEqual([358, 358]);
  expect(receipt.buttonWidth).toBe(240);

  // Turning a phone sideways gives the layout room to keep its own widths.
  const turned = 'phone-job-notification-reflow';
  const setWidth = (width: string) =>
    page.locator(`#${turned}`).evaluate((host, width) => {
      (host as HTMLElement).style.width = width;
    }, width);
  await setWidth('700px');
  await expect.poll(async () => (await layout(turned)).reflowed).toBe(false);
  expect((await layout(turned)).contentWidth).toBeLessThanOrEqual(700);
  await setWidth('358px');
  await expect.poll(async () => (await layout(turned)).reflowed).toBe(true);
  expect((await layout(turned)).contentWidth).toBeLessThanOrEqual(358);
});

test('keeps a reflowed card at its own max-width when the pane is laid out after mounting', async ({
  page,
}) => {
  const receipt = JSON.parse(
    readFileSync(
      new URL('./fixtures/phone-receipt.json', import.meta.url),
      'utf8'
    )
  ) as { html: string };
  // An image keeps the cap every image has, as on desktop.
  const fixedCard =
    '<div style="width:600px"><div style="width:300px;max-width:300px">Card</div><img width="300" height="20" style="max-width:150px" src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="></div>';
  // The app mounts a message while its pane is still 0px wide.
  await page.evaluate(
    (bodies) => {
      const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
      for (const [id, html] of Object.entries(bodies)) {
        const host = document.createElement('div');
        host.id = id;
        host.style.width = '0px';
        document.body.append(host);
        mountEmailBody(host, prepareEmailBody({ html }), {
          theme: themes.light,
          adaptColors: false,
          normalizeFonts: false,
          reflowWideContent: true,
        });
      }
    },
    { 'late-receipt': receipt.html, 'late-fixed-card': fixedCard }
  );
  const measure = (id: string, cardText: string) =>
    page.locator(`#${id}`).evaluate((host, cardText) => {
      const content = host.shadowRoot?.querySelector('div');
      const card = [...(content?.querySelectorAll('a,div') ?? [])].find(
        (element) =>
          element.childElementCount === 0 && element.textContent === cardText
      );
      if (!content || !card) throw new Error('expected the card');
      return {
        contentWidth: content.scrollWidth,
        cardWidth: card.getBoundingClientRect().width,
        imageWidth: content.querySelector('img')?.getBoundingClientRect().width,
      };
    }, cardText);
  const setWidth = (id: string, width: string) =>
    page.locator(`#${id}`).evaluate((host, width) => {
      (host as HTMLElement).style.width = width;
    }, width);

  await setWidth('late-receipt', '358px');
  await expect
    .poll(
      async () => (await measure('late-receipt', 'Track package')).cardWidth
    )
    .toBe(240);
  expect(
    (await measure('late-receipt', 'Track package')).contentWidth
  ).toBeLessThanOrEqual(358);

  // A card sized to fit the first width narrows when the pane does.
  await setWidth('late-fixed-card', '358px');
  await expect
    .poll(async () => (await measure('late-fixed-card', 'Card')).cardWidth)
    .toBe(300);
  expect((await measure('late-fixed-card', 'Card')).imageWidth).toBe(300);
  await setWidth('late-fixed-card', '250px');
  await expect
    .poll(async () => (await measure('late-fixed-card', 'Card')).contentWidth)
    .toBeLessThanOrEqual(250);
  expect((await measure('late-fixed-card', 'Card')).cardWidth).toBe(250);
});

test('collapsed HTML stays within three lines without replacing image resources', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    // Match the reader's outer clamp. Containment must not let the full body
    // escape this summary when the renderer establishes its own layout boundary.
    const wrapper = document.createElement('div');
    wrapper.style.cssText =
      'width:240px;font:16px/20px sans-serif;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden';
    const host = document.createElement('div');
    wrapper.append(host);
    document.body.append(wrapper);
    let resolutions = 0;
    const renderer = mountEmailBody(
      host,
      prepareEmailBody({
        html: `<p style="margin:0">${'A line of text<br>'.repeat(20)}</p><img src="cid:photo">`,
      }),
      {
        theme: themes.light,
        adaptColors: false,
        normalizeFonts: false,
        expanded: false,
        async resolveImages() {
          resolutions++;
        },
      }
    );
    const image = host.shadowRoot!.querySelector('img');
    const frame = () => new Promise(requestAnimationFrame);
    await frame();
    const collapsed = wrapper.getBoundingClientRect().height;
    renderer.setExpanded(true);
    await frame();
    const expanded = wrapper.getBoundingClientRect().height;
    renderer.setExpanded(false);
    await frame();
    const collapsedAgain = wrapper.getBoundingClientRect().height;
    const sameImage = host.shadowRoot!.querySelector('img') === image;
    renderer.dispose();
    wrapper.remove();
    return { collapsed, expanded, collapsedAgain, sameImage, resolutions };
  });
  expect(result.collapsed).toBe(60);
  expect(result.expanded).toBeGreaterThan(300);
  expect(result.collapsedAgain).toBe(60);
  expect(result.sameImage).toBe(true);
  expect(result.resolutions).toBe(1);
});

test('aborts replaced resources, releases late results, and handles rejected adapters', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    document.body.append(host);
    const signals: AbortSignal[] = [];
    const released: number[] = [];
    const errors: string[] = [];
    let finish = () => {};
    const options = {
      theme: themes.light,
      adaptColors: true,
      normalizeFonts: false,
    };
    const renderer = mountEmailBody(
      host,
      prepareEmailBody({ html: '<p>First</p>' }),
      {
        ...options,
        async resolveImages(_root, lifetime) {
          signals.push(lifetime.signal);
          await new Promise<void>((resolve) => {
            finish = resolve;
          });
          lifetime.onDispose(() => released.push(1));
        },
      }
    );
    await Promise.resolve();
    renderer.update(prepareEmailBody({ html: '<p>Second</p>' }), {
      ...options,
      async resolveImages(_root, lifetime) {
        signals.push(lifetime.signal);
        throw new Error('Image unavailable');
      },
      onResourceError(error) {
        errors.push(String(error));
      },
    });
    finish();
    await new Promise((resolve) => setTimeout(resolve, 20));
    const text = host.shadowRoot!.querySelector('div')!.textContent;
    renderer.dispose();
    return {
      aborted: signals.map((signal) => signal.aborted),
      released,
      errors,
      text,
    };
  });
  expect(result).toEqual({
    aborted: [true, true],
    released: [1],
    errors: ['Error: Image unavailable'],
    text: 'Second',
  });
});

test('theme updates start from prepared content rather than accumulating color transforms', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    document.body.append(host);
    const prepared = prepareEmailBody({
      html: '<p style="color:rgb(30,30,30);background-color:white">Text <a style="color:rgb(10,100,220)" href="https://example.com">Link</a></p>',
    });
    const frame = () => new Promise(requestAnimationFrame);
    const renderer = mountEmailBody(host, prepared, {
      theme: themes.light,
      adaptColors: true,
      normalizeFonts: false,
    });
    await frame();
    const light = host.shadowRoot!.querySelector('p')!.getAttribute('style');
    renderer.update(prepared, {
      theme: themes.dark,
      adaptColors: true,
      normalizeFonts: false,
    });
    await frame();
    const dark = host.shadowRoot!.querySelector('p')!.getAttribute('style');
    renderer.update(prepared, {
      theme: themes.light,
      adaptColors: true,
      normalizeFonts: false,
    });
    await frame();
    const lightAgain = host
      .shadowRoot!.querySelector('p')!
      .getAttribute('style');
    renderer.dispose();
    return { light, dark, lightAgain };
  });
  expect(result.dark).not.toEqual(result.light);
  expect(result.lightAgain).toEqual(result.light);
});

test('background adaptation preserves designed buttons and removes nested page backgrounds', async ({
  page,
}) => {
  const colors = await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    document.body.append(host);
    const renderer = mountEmailBody(
      host,
      prepareEmailBody({
        html: '<div id="outer" style="background-color:white"><div id="inner" style="background-color:#f2f2f2">Text</div></div><div id="border" style="background-color:#51b1e7;padding:1px"><a id="face" style="background-color:#e4ecf2;color:#51b1e7">Button</a></div><a id="dark" style="background-color:#7e82c9;color:white">Button</a>',
      }),
      { theme: themes.dark, adaptColors: true, normalizeFonts: true }
    );
    await new Promise(requestAnimationFrame);
    const result = Object.fromEntries(
      ['outer', 'inner', 'border', 'face', 'dark'].map((id) => [
        id,
        (host.shadowRoot!.querySelector(`#${id}`) as HTMLElement).style
          .backgroundColor,
      ])
    );
    renderer.dispose();
    return result;
  });
  expect(colors).toEqual({
    outer: 'transparent',
    inner: 'transparent',
    border: 'rgb(81, 177, 231)',
    face: 'rgb(228, 236, 242)',
    dark: 'rgb(126, 130, 201)',
  });
});

test('background adaptation removes light gradients and leaves text on images or dark gradients alone', async ({
  page,
}) => {
  const styles = await page.evaluate(async () => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const host = document.createElement('div');
    document.body.append(host);
    const image =
      'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aL1sAAAAASUVORK5CYII=';
    const renderer = mountEmailBody(
      host,
      prepareEmailBody({
        html: `<div id="light" style="background:linear-gradient(#ffffff,#f4f4f4);color:#222222">Light gradient</div><div id="layered" style="background-color:#111111;background-image:linear-gradient(#ffffff,#ffffff)">Layered</div><div id="dark" style="background-image:linear-gradient(#1a1a2e,#16213e)"><p id="dark-text" style="color:#ffffff">Dark hero</p></div><table id="photo" background="${image}"><tr><td id="photo-text" style="color:#222222">Text on a photo<div id="photo-card" style="background-color:#ffffff">Card</div></td></tr></table>`,
      }),
      { theme: themes.dark, adaptColors: true, normalizeFonts: false }
    );
    await new Promise(requestAnimationFrame);
    const style = (id: string) =>
      getComputedStyle(host.shadowRoot!.querySelector(`#${id}`)!);
    const result = {
      lightImage: style('light').backgroundImage,
      lightColor: style('light').color,
      layeredImage: style('layered').backgroundImage,
      darkImage: style('dark').backgroundImage,
      darkTextColor: style('dark-text').color,
      photoImage: style('photo').backgroundImage,
      photoTextColor: style('photo-text').color,
      photoCard: style('photo-card').backgroundColor,
    };
    renderer.dispose();
    return result;
  });
  expect(styles.lightImage).toBe('none');
  expect(styles.lightColor).toMatch(/^oklch/);
  expect(styles.layeredImage).toContain('linear-gradient');
  expect(styles.darkImage).toContain('linear-gradient');
  expect(styles.darkTextColor).toBe('rgb(255, 255, 255)');
  expect(styles.photoImage).toContain('url(');
  expect(styles.photoTextColor).toBe('rgb(34, 34, 34)');
  expect(styles.photoCard).toBe('rgb(255, 255, 255)');
});

test('dark-mode tweaks without a dark background leave the usual light rendering', async ({
  page,
}) => {
  const html =
    '<style>@media (prefers-color-scheme: dark){a{color:#99ccff !important}}</style><table><tr><td><p style="color:#222222">Hello <a href="https://example.com">link</a></p></td></tr></table>';
  const results = await page.evaluate(async (html) => {
    const { prepareEmailBody, mountEmailBody, themes } = window.emailRenderer;
    const read = async (adaptColors: boolean) => {
      const host = document.createElement('div');
      document.body.append(host);
      const renderer = mountEmailBody(host, prepareEmailBody({ html }), {
        theme: themes.dark,
        adaptColors,
        normalizeFonts: false,
      });
      await new Promise(requestAnimationFrame);
      const root = host.shadowRoot!;
      const result = {
        panel: (root.lastElementChild as HTMLElement).style.backgroundColor,
        text: getComputedStyle(root.querySelector('p')!).color,
        link: getComputedStyle(root.querySelector('a')!).color,
      };
      renderer.dispose();
      host.remove();
      return result;
    };
    return { panel: await read(false), adapted: await read(true) };
  }, html);
  // The white panel is a light canvas, so the sender's dark link color
  // doesn't apply there.
  expect(results.panel.panel).toBe('white');
  expect(results.panel.link).not.toBe('rgb(153, 204, 255)');
  // Adapted, the dark text is recolored for the dark theme as usual.
  expect(results.adapted.panel).toBe('');
  expect(results.adapted.text).not.toBe('rgb(34, 34, 34)');
});
