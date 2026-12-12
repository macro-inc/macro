import type { JSHandle } from '@playwright/test';
import { loadAppSteadily } from './harness/drafts';
import { expect, test } from './harness/fixtures';
import { fileIntoDrive } from './harness/ways-faults';

const file = {
  filename: 'notes.txt',
  mimeType: 'text/plain',
  fileType: 'txt',
  text: 'Fresh file content.',
};

for (const mobile of [false, true]) {
  test.describe(`file loading across a session transition on ${mobile ? 'phone' : 'desktop'}`, () => {
    test.use({
      provider: 'GMAIL',
      viewport: mobile
        ? { width: 390, height: 844 }
        : { width: 1440, height: 1000 },
      isMobile: mobile,
      hasTouch: mobile,
    });

    // Desktop uses Drive's FileDetailLoadGate; a touch code URL keeps the
    // legacy BlockLoader. Neither may publish a body from the retired session.
    test('restarts a delayed file load once with fresh metadata', async ({
      page,
      mailbox,
    }) => {
      await loadAppSteadily(page);
      // The page starts under a cache mirror another account left, so the
      // cache owner's first report retires that account's session.
      await page.addInitScript(() => {
        if (localStorage.getItem('graphql-cache:scope')) return;
        const scope = crypto.randomUUID();
        localStorage.setItem('graphql-cache:scope', scope);
        localStorage.setItem(
          'graphql-cache:authority-hint:v1',
          JSON.stringify({
            identity: scope,
            account: 'macro|previous@example.com',
            generation: crypto.randomUUID(),
            ready: true,
          })
        );
      });
      await mailbox.deliver({
        from: 'reader@example.com',
        subject: 'Attached notes',
        text: 'The notes are attached.',
        attachments: [
          {
            filename: file.filename,
            mimeType: file.mimeType,
            base64: Buffer.from(file.text).toString('base64'),
          },
        ],
      });
      const thread = await mailbox.synced('Attached notes');
      const copy = await fileIntoDrive(mailbox, thread.id, file);
      const firstBody = Promise.withResolvers<void>();
      const releaseBody = Promise.withResolvers<void>();
      let bodies = 0;
      let metadata = 0;
      // Metadata read before the owner starts belongs to the retired session.
      let before = 0;
      let ownerStarts = 0;
      // The cache owner starts once the file's body is requested, so its
      // first report lands while that body is held.
      await page.route(
        /\/cache\.coordinator\.shared-worker-[^/]*\.js$/,
        async (route) => {
          ownerStarts++;
          await firstBody.promise;
          await route.fallback();
        }
      );
      await page.route(`**/dss/documents/${copy}`, (route) => {
        if (route.request().method() === 'GET') metadata++;
        return route.fallback();
      });
      await page.route(
        `**/dss/documents/${copy}/location_v3?*`,
        async (route) => {
          // The harness files metadata but not the attachment's Drive bytes.
          // Preserve the real location response and supply those bytes below.
          const response = await route.fetch();
          const location = await response.json();
          await route.fulfill({
            response,
            json: {
              ...location,
              presignedUrl: new URL(`/file-body/${copy}`, page.url()).href,
            },
          });
        }
      );
      await page.route(`**/file-body/${copy}`, async (route) => {
        bodies++;
        const first = bodies === 1;
        if (first) {
          before = metadata;
          firstBody.resolve();
          await releaseBody.promise;
        }
        await route.fulfill({
          contentType: file.mimeType,
          body: first ? 'Discarded file content.' : file.text,
        });
      });

      let textWatch:
        | JSHandle<{ retired: boolean; stop: () => void }>
        | undefined;
      try {
        await mailbox.open(`/app/code/${copy}`);
        await expect
          .poll(() => bodies, {
            message: 'The file body was never requested',
          })
          .toBeGreaterThan(0);
        textWatch = await page.evaluateHandle(() => {
          const result = { retired: false, stop: () => observer.disconnect() };
          const inspect = (text: string | null) => {
            if (text?.includes('Discarded file content.'))
              result.retired = true;
          };
          const observer = new MutationObserver((records) => {
            for (const record of records) {
              inspect(record.oldValue);
              inspect(record.target.textContent);
              for (const node of [...record.addedNodes, ...record.removedNodes])
                inspect(node.textContent);
            }
          });
          observer.observe(document.body, {
            subtree: true,
            childList: true,
            characterData: true,
            characterDataOldValue: true,
          });
          return result;
        });
        await expect
          .poll(() =>
            page.evaluate(() =>
              performance
                .getEntriesByName('macro.cache.generation-baseline')
                .some(
                  (entry) =>
                    (entry as PerformanceMark).detail?.retirement === 'session'
                )
            )
          )
          .toBe(true);
        // The owner is bound to the signed-in account after it retired the
        // previous account's session.
        await expect
          .poll(() =>
            page.evaluate(() => {
              const raw = localStorage.getItem(
                'graphql-cache:authority-hint:v1'
              );
              return raw ? JSON.parse(raw).account : null;
            })
          )
          .toBe(mailbox.user.macroUserId);
        expect(ownerStarts).toBeGreaterThan(0);
        releaseBody.resolve();
        await expect(page.locator('.cm-content')).toHaveText(file.text);
        expect(await textWatch.evaluate((watch) => watch.retired)).toBe(false);
        await expect(
          page.getByText('Discarded file content.', { exact: true })
        ).toHaveCount(0);
        expect(bodies).toBe(2);
        expect(metadata).toBeGreaterThan(before);
      } finally {
        releaseBody.resolve();
        await textWatch?.evaluate((watch) => watch.stop()).catch(() => {});
        await textWatch?.dispose();
      }
    });
  });
}
