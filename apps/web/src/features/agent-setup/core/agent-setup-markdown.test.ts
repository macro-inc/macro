import { describe, expect, it } from 'vitest';
import {
  type AgentSetupCopy,
  agentSetupMarkdown,
  markdownParts,
} from './agent-setup-markdown';

const COPY = new Proxy({} as AgentSetupCopy, {
  get: (_, key) => String(key),
});

describe('agentSetupMarkdown', () => {
  it('gives the token, the SDK and docs, with no step that pairs a local agent', () => {
    const page = agentSetupMarkdown({
      copy: COPY,
      apiKey: 'token',
      teamJoinFailed: false,
      openAppUrl: 'https://app.test/done',
    });
    const markdown = `${page.token}\n\n${page.rest}`;

    expect(page.token).toContain('```text\ntoken\n```');
    expect(page.token).toContain('noMacroAi');
    expect(markdown).toContain('npm install @macro-inc/sdk');
    expect(markdown).not.toContain('macrod');
    expect(
      markdownParts(markdown).flatMap((part) =>
        part.t === 'link' ? [part.url] : []
      )
    ).toEqual(
      expect.arrayContaining([
        'https://macro.com/docs',
        'https://sdk.macro.com',
      ])
    );
  });

  it('says an issued token was shown before and still links to confirming', () => {
    const page = agentSetupMarkdown({
      copy: COPY,
      apiKey: undefined,
      teamJoinFailed: true,
      openAppUrl: 'https://app.test/done',
    });

    expect(page.token).toContain('tokenIssued');
    expect(page.token).toContain('noMacroAi');
    expect(page.token).toContain('teamJoinFailed');
    expect(page.token).not.toContain('```text');
    expect(page.rest).toContain('(https://app.test/done)');
  });
});

describe('markdownParts', () => {
  it('finds links between text and keeps every other character', () => {
    expect(
      markdownParts('- [Docs](https://docs.test)\n- [SDK](https://sdk.test)\n')
    ).toEqual([
      { t: 'text', text: '- ' },
      { t: 'link', label: 'Docs', url: 'https://docs.test' },
      { t: 'text', text: '\n- ' },
      { t: 'link', label: 'SDK', url: 'https://sdk.test' },
      { t: 'text', text: '\n' },
    ]);
  });

  it('leaves code that only looks close to a link as text', () => {
    const code = 'const list = [a, b]; call(list);';

    expect(markdownParts(code)).toEqual([{ t: 'text', text: code }]);
  });
});
