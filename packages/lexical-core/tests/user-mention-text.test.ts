// @vitest-environment jsdom
import { createHeadlessEditor } from '@lexical/headless';
import { describe, expect, it } from 'vitest';
import { SupportedNodeTypes } from '../node-list';
import { $createUserMentionNode } from '../nodes/UserMentionNode';

function mentionText(userId: string, displayName: string): string {
  const editor = createHeadlessEditor({ nodes: SupportedNodeTypes });
  let text = '';
  editor.update(
    () => {
      text = $createUserMentionNode({
        userId,
        email: displayName,
        displayName,
      }).getTextContent();
    },
    { discrete: true }
  );
  return text;
}

describe('user mention text', () => {
  it('reads Grok Build as @build, even a mention written as Cursor', () => {
    expect(
      mentionText('bot|00000000-0000-0000-0000-00000000c5c5', 'Cursor')
    ).toBe('@build');
  });

  it('reads anyone else by the name written with the mention', () => {
    expect(mentionText('macro|ada@example.com', 'Ada')).toBe('@Ada');
  });
});
