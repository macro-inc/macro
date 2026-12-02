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
    const markdown = agentSetupMarkdown({
      copy: COPY,
      apiKey: 'token',
      teamJoinFailed: false,
      openAppUrl: 'https://app.test/done',
    });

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
