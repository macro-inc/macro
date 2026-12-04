import { describe, expect, it } from 'vitest';
import {
  appendToArtifact,
  editArtifactElement,
  readPickedElement,
  slideBackground,
  sourceElement,
  styleDeclarations,
  styleProperty,
  withStyleProperty,
} from './artifact-source-edit';

const SLIDE =
  '<section class="slide"><h1 style="color: red; margin: 0">Title</h1><p>Body</p><aside>Notes</aside></section>';

const COMPONENT = `<!doctype html>
<html><head><title>Card</title></head><body><x-dc><div style="padding: {{pad}}px; color: #000"><span>{{label}}</span><b>Fixed</b></div></x-dc></body></html>`;

describe('styleDeclarations', () => {
  it('splits only at the semicolons that end declarations', () => {
    expect(
      styleDeclarations(
        'background: url("a;b.png"); width: {{w; 2}}px; font: 12px/1 "A;B"'
      )
    ).toEqual([
      'background: url("a;b.png")',
      'width: {{w; 2}}px',
      'font: 12px/1 "A;B"',
    ]);
  });
});

describe('withStyleProperty', () => {
  it('replaces a property and the longhands its shorthand covers', () => {
    expect(
      withStyleProperty(
        'margin-top: 4px; color: red; margin: 0',
        'margin',
        '8px'
      )
    ).toBe('color: red; margin: 8px');
  });

  it('removes a property set to null', () => {
    expect(withStyleProperty('color: red; width: 4px', 'color', null)).toBe(
      'width: 4px'
    );
  });

  it('reads back what it wrote', () => {
    const style = withStyleProperty('', 'Font-Size', ' 24px ');
    expect(styleProperty(style, 'font-size')).toBe('24px');
  });
});

describe('editArtifactElement', () => {
  it('restyles an element of a slide by its path', () => {
    const edited = editArtifactElement(SLIDE, 'slide', [0], {
      kind: 'style',
      property: 'color',
      value: 'blue',
    })._unsafeUnwrap();

    expect(edited).toBe(
      '<section class="slide"><h1 style="margin: 0; color: blue">Title</h1><p>Body</p><aside>Notes</aside></section>'
    );
  });

  it('retags an element, keeping its attributes and content', () => {
    const edited = editArtifactElement(SLIDE, 'slide', [0], {
      kind: 'tag',
      tag: 'h2',
    })._unsafeUnwrap();
    expect(edited).toContain('<h2 style="color: red; margin: 0">Title</h2>');
  });

  it('duplicates and removes elements', () => {
    const duplicated = editArtifactElement(SLIDE, 'slide', [1], {
      kind: 'duplicate',
    })._unsafeUnwrap();
    expect(duplicated).toContain('<p>Body</p><p>Body</p>');

    const removed = editArtifactElement(SLIDE, 'slide', [1], {
      kind: 'remove',
    })._unsafeUnwrap();
    expect(removed).not.toContain('<p>');
  });

  it('never removes or retags the slide itself', () => {
    expect(
      editArtifactElement(SLIDE, 'slide', [], {
        kind: 'remove',
      })._unsafeUnwrapErr()
    ).toEqual({ kind: 'invalid' });
  });

  it('drops what the runtimes added when content is retyped', () => {
    const edited = editArtifactElement(SLIDE, 'slide', [1], {
      kind: 'content',
      html: 'New <x-icon name="star" data-dc-bound="" data-macro-at="1.0"><svg></svg></x-icon><em contenteditable="true" data-macro-at="1.1">text</em>',
    })._unsafeUnwrap();

    expect(edited).toContain(
      '<p>New <x-icon name="star"></x-icon><em>text</em></p>'
    );
  });

  it("refuses to retype text a component's logic writes", () => {
    expect(
      editArtifactElement(COMPONENT, 'component', [0, 0], {
        kind: 'content',
        html: 'Typed',
      })._unsafeUnwrapErr()
    ).toEqual({ kind: 'bound' });
  });

  it('retypes fixed text inside a component and keeps its holes', () => {
    const edited = editArtifactElement(COMPONENT, 'component', [0, 1], {
      kind: 'content',
      html: 'Changed',
    })._unsafeUnwrap();

    expect(edited).toContain('<b>Changed</b>');
    expect(edited).toContain('padding: {{pad}}px');
    expect(edited.startsWith('<!doctype html>')).toBe(true);
  });

  it('refuses event handler attributes', () => {
    expect(
      editArtifactElement(SLIDE, 'slide', [0], {
        kind: 'attribute',
        name: 'onclick',
        value: 'run()',
      })._unsafeUnwrapErr()
    ).toEqual({ kind: 'invalid' });
  });

  it('reports a path that leads nowhere', () => {
    expect(
      editArtifactElement(SLIDE, 'slide', [9], {
        kind: 'remove',
      })._unsafeUnwrapErr()
    ).toEqual({ kind: 'not-found' });
  });

  it('reports a slide with no section', () => {
    expect(
      editArtifactElement('<div></div>', 'slide', [0], {
        kind: 'remove',
      })._unsafeUnwrapErr()
    ).toEqual({ kind: 'malformed' });
  });
});

describe('appendToArtifact', () => {
  it('adds before the speaker notes and says where', () => {
    const { html, path } = appendToArtifact(
      SLIDE,
      'slide',
      '<p>Added</p>'
    )._unsafeUnwrap();

    expect(html).toContain('<p>Body</p><p>Added</p><aside>Notes</aside>');
    expect(path).toEqual([2]);
  });

  it('refuses markup with no element', () => {
    expect(
      appendToArtifact(SLIDE, 'slide', 'just text')._unsafeUnwrapErr()
    ).toEqual({ kind: 'invalid' });
  });
});

describe('sourceElement', () => {
  it('reads the element as written and whether its text is bound', () => {
    expect(sourceElement(COMPONENT, 'component', [0])).toEqual({
      tag: 'div',
      style: 'padding: {{pad}}px; color: #000',
      attributes: { style: 'padding: {{pad}}px; color: #000' },
      bound: true,
      shape: 'div',
    });
  });

  it('reads the elements around it on the way to it', () => {
    expect(sourceElement(COMPONENT, 'component', [0, 1])?.shape).toBe(
      'div/span b'
    );
    expect(sourceElement(COMPONENT, 'component', [])?.shape).toBe('');
  });
});

describe('readPickedElement', () => {
  it('ignores a message that is not a picked element', () => {
    expect(readPickedElement({ path: 'nope' })).toBeUndefined();
    expect(readPickedElement(undefined)).toBeUndefined();
  });
});

describe('slideBackground', () => {
  it("reads a colour the slide's own style writes", () => {
    expect(
      slideBackground(
        '<section style="padding: 0; background: #0a0a0a"></section>'
      )
    ).toBe('#0a0a0a');
    expect(
      slideBackground(
        '<section style="background-color: rgb(1, 2, 3)"></section>'
      )
    ).toBe('rgb(1, 2, 3)');
  });

  it('reads nothing for images, gradients or a stylesheet background', () => {
    expect(
      slideBackground(
        '<section style="background: linear-gradient(red, blue)"></section>'
      )
    ).toBeUndefined();
    expect(slideBackground('<section class="dark"></section>')).toBeUndefined();
  });
});
