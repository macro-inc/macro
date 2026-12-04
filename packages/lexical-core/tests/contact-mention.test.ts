// @vitest-environment jsdom
import { createHeadlessEditor } from '@lexical/headless';
import { $generateHtmlFromNodes, $generateNodesFromDOM } from '@lexical/html';
import { $getRoot, $isParagraphNode } from 'lexical';
import { describe, expect, it } from 'vitest';
import { NodeReplacements, SupportedNodeTypes } from '../node-list';
import { $isContactMentionNode } from '../nodes/ContactMentionNode';
import { markdownToSerializedEditorStateWithIds } from '../utils/markdown-state';

const company = {
  contactId: '01a239bd-23a0-7ca9-8000-000000000001',
  name: 'Harbor Supply',
  emailOrDomain: '',
  isCompany: true,
};
const markdown = `Call <m-contact-mention>${JSON.stringify(company)}</m-contact-mention> today`;

function editorWith(text: string) {
  const editor = createHeadlessEditor({
    nodes: [...SupportedNodeTypes, ...NodeReplacements],
  });
  editor.setEditorState(
    editor.parseEditorState(markdownToSerializedEditorStateWithIds(text))
  );
  return editor;
}

describe('ContactMentionNode', () => {
  it('reads a company without a domain as its name', () => {
    const editor = editorWith(markdown);
    expect(
      editor.getEditorState().read(() => $getRoot().getTextContent())
    ).toBe('Call Harbor Supply today');
  });

  it('copies and pastes a company without a domain as a chip', () => {
    const editor = editorWith(markdown);
    const html = editor.read(() => $generateHtmlFromNodes(editor));
    expect(html).toContain('>Harbor Supply</span>');
    editor.update(
      () => {
        const nodes = $generateNodesFromDOM(
          editor,
          new DOMParser().parseFromString(html, 'text/html')
        );
        $getRoot()
          .clear()
          .append(...nodes);
        const paragraph = $getRoot().getFirstChild();
        const chip = $isParagraphNode(paragraph)
          ? paragraph.getChildren().find($isContactMentionNode)
          : undefined;
        expect(chip?.getContactId()).toBe(company.contactId);
        expect(chip?.getEmailOrDomain()).toBe('');
      },
      { discrete: true }
    );
  });
});
