import ArrowUpRight from '@icon/system/regular/arrow-up-right.svg';
import { setPageSeo } from '../../../app/utils/utilSeo';
import { FeaturePageFaq, FeaturePageSection } from '../components/FeaturePage';
import { HomepageClosing } from '../components/HomepageClosing';
import { ProductBrand, ProductPage } from '../components/product/ProductPage';
import { SdkCode, SdkInstall } from '../components/sdk/SdkCode';
import { SdkEventStream } from '../components/sdk/SdkEventStream';
import { SdkFlow } from '../components/sdk/SdkFlow';
import '../components/feature-screenshot.css';
import './sdk-page.css';

export const SDK_NPM_URL = 'https://www.npmjs.com/package/@macro-inc/sdk';
const INSTALL = 'npm install @macro-inc/sdk';

const FIRST_SCRIPT = `import { Macro } from '@macro-inc/sdk';

const macro = new Macro({});
const results = macro.search.all('launch', { maxItems: 10 });

const matches = [];
for await (const { type, entity } of results) {
  const link = 'webUrl' in entity ? entity.webUrl() : entity.id;
  matches.push({ type, link });
}

if (matches.length) console.table(matches);
else console.log('No matches. Try another search term.');`;

const sdkFaq = [
  {
    q: 'Which parts of Macro can I use?',
    a: 'The SDK covers email, chat, documents, tasks, calendars, calls, CRM records, and databases.',
  },
  {
    q: 'Can I run a script on a schedule?',
    a: 'Yes. Use the SDK to create a Macro Routine that runs TypeScript on a schedule. For example, every Monday it can post overdue tasks in your team’s channel.',
  },
  {
    q: 'Whose permissions does my script use?',
    a: 'Your script has the same access as the account that created its API key. Macro checks access on every request.',
  },
  {
    q: 'Can I use JavaScript?',
    a: 'Yes. The package ships as an ES module with TypeScript types included.',
  },
  {
    q: 'When would I use MCP?',
    a: (
      <>
        Use <a href="/docs/AI/mcp/overview">MCP</a> to connect Claude or ChatGPT
        to Macro. Use the SDK to write your own scripts or build an agent into
        your app.
      </>
    ),
  },
];

export function RouteSdk() {
  setPageSeo({
    title: 'Macro SDK — Build on your workspace',
    description:
      'Use one TypeScript client to read email, create tasks and post in Macro channels. Build your own tools and agents with @macro-inc/sdk.',
    path: '/sdk',
  });
  return (
    <ProductPage auraAccent="#8496e7">
      <div class="sdk-page">
        <header class="feature-page-hero email-page-hero" data-product="SDK">
          <ProductBrand product="SDK" />
          <h1>Build on your workspace.</h1>
          <p class="email-page-hero-description">
            Build agents, automations, and integrations across your entire
            workspace with one TypeScript SDK.
          </p>
          <div class="feature-page-hero-actions sdk-hero-actions">
            <a
              class="site-nav-start feature-page-cta sdk-npm-cta"
              href={SDK_NPM_URL}
              target="_blank"
              rel="noreferrer"
            >
              View on npm
              <ArrowUpRight aria-hidden="true" />
            </a>
            <SdkInstall command={INSTALL} />
          </div>
        </header>

        <FeaturePageSection
          id="sdk-uses"
          title="Read and write data in Macro."
          description="Use one API key to automate work across Macro. Your script can turn a call transcript into meeting notes and assign follow-up tasks."
        >
          <SdkFlow />
        </FeaturePageSection>

        <FeaturePageSection
          id="sdk-events"
          title="Respond to events in real time."
          description="Run code whenever something happens in Macro. Turn incoming emails into tasks, notify your team in chat, or trigger a workflow in another app."
        >
          <SdkEventStream />
        </FeaturePageSection>

        <section
          class="feature-page-section sdk-section"
          id="sdk-setup"
          aria-labelledby="sdk-setup-title"
        >
          <header class="product-feature-intro">
            <h2 id="sdk-setup-title">Run your first script.</h2>
            <p>
              Use the Macro SDK in TypeScript or JavaScript. You’ll need a Macro
              account and a runtime like Node.js or Bun.
            </p>
          </header>
          <ol class="sdk-steps">
            <li class="sdk-step">
              <h3>Install the package</h3>
              <p>Add the SDK to your project from npm.</p>
              <SdkInstall command={INSTALL} />
            </li>
            <li class="sdk-step">
              <h3>Create an API key</h3>
              <p>
                In Macro, open <strong>Settings → API Keys</strong> and create a
                key. Macro shows it only once. Replace <code>mak_…</code> below
                with your key. Building an agent? Give it{' '}
                <a href="/app/signup/agent" target="_self">
                  its own account
                </a>{' '}
                so it acts under its own name and permissions.
              </p>
              <SdkInstall command="export MACRO_API_KEY=mak_…" />
            </li>
            <li class="sdk-step">
              <h3>Search your workspace</h3>
              <p>
                Save this as <code>first-script.ts</code>. One search finds
                “launch” across email, chat, docs, and call transcripts. Try a
                project name your team uses.
              </p>
              <SdkCode file="first-script.ts" code={FIRST_SCRIPT} />
              <p class="sdk-run">
                Run it with Bun or use <code>node first-script.ts</code> with
                Node.js 24. You’ll see up to ten matches.
              </p>
              <SdkInstall command="bun first-script.ts" />
            </li>
          </ol>
          <div class="sdk-next">
            <div>
              <h3>SDK documentation</h3>
              <p>
                Find setup instructions, examples, and release history on npm.
              </p>
            </div>
            <a
              class="sdk-next-link"
              href={SDK_NPM_URL}
              target="_blank"
              rel="noreferrer"
            >
              @macro-inc/sdk on npm <ArrowUpRight aria-hidden="true" />
            </a>
          </div>
        </section>

        <FeaturePageFaq
          id="sdk-faq-title"
          title="Questions about the Macro SDK"
          items={sdkFaq}
        />
      </div>
      <HomepageClosing />
    </ProductPage>
  );
}
