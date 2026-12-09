import {
  type ArtifactItem,
  sortKeysBetween,
  translation,
} from '@macro-inc/graphics';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { SourceEditError } from '../core/artifact-source-edit';
import { createArtifactEditing } from './create-artifact-editing';

const ORDER = sortKeysBetween(null, null, 1)[0]!;

const artifact = (html: string): ArtifactItem => ({
  id: 'artifact',
  type: 'artifact',
  placement: { parentId: 'scene-root', sortKey: ORDER },
  transform: translation(0, 0),
  appearance: { fill: 'transparent', stroke: 'transparent' },
  geometry: {
    title: '',
    html,
    width: 800,
    height: 600,
    designWidth: 800,
    designHeight: 600,
    presentOrder: ORDER,
  },
});

/** Editing over one artifact whose changes land in a signal, as a canvas's do. */
function editSource(html: string) {
  const [item, setItem] = createSignal(artifact(html));
  const refused: SourceEditError[] = [];
  const editing = createArtifactEditing({
    item,
    change: (_id, content) =>
      setItem((current) => ({
        ...current,
        geometry: { ...current.geometry, ...content },
      })),
    undo: () => {},
    redo: () => {},
    onRefused: (error) => refused.push(error),
  });
  const pick = (path: number[], tag: string) =>
    editing.onEdit({ select: { path, tag, rect: {}, styles: {} } });
  return { editing, html: () => item().geometry.html, refused, pick };
}

const editPage = (body: string) =>
  editSource(`<!doctype html>\n<html><head></head><body>${body}</body></html>`);

describe('artifact element editing', () => {
  it('writes retyped text to the element the frame retyped', () =>
    createRoot((dispose) => {
      const { editing, html } = editPage('<h1>Title</h1><p>Body</p>');
      editing.onEdit({
        content: {
          path: [0],
          tag: 'h1',
          html: 'New title',
          before: 'Title',
          scripted: false,
        },
      });
      expect(html()).toContain('<h1>New title</h1><p>Body</p>');
      dispose();
    }));

  it("refuses retyped text when a page's scripts put another element in its place", () =>
    createRoot((dispose) => {
      // The frame's second element is the heading: a script added one first.
      const { editing, html, refused } = editPage('<h1>Title</h1><p>Body</p>');
      const before = html();
      editing.onEdit({
        content: {
          path: [1],
          tag: 'h1',
          html: 'New title',
          before: 'Title',
          scripted: false,
        },
      });
      expect(html()).toBe(before);
      expect(refused).toEqual([{ kind: 'not-found' }]);
      dispose();
    }));

  it('refuses retyped text whose words a script wrote', () =>
    createRoot((dispose) => {
      // A script put a copy of the note in its place, counting in it.
      const { editing, html, refused } = editPage(
        '<h1>Title</h1><p>Counted note</p>'
      );
      const before = html();
      editing.onEdit({
        content: {
          path: [1],
          tag: 'p',
          html: 'Counted 3!',
          before: 'Counted 3',
          scripted: false,
        },
      });
      expect(html()).toBe(before);
      expect(refused).toEqual([{ kind: 'scripted' }]);
      dispose();
    }));

  it('refuses retyped text a script changed while it was typed', () =>
    createRoot((dispose) => {
      const { editing, html, refused } = editPage('<h1>Fast</h1>');
      const before = html();
      editing.onEdit({
        content: {
          path: [0],
          tag: 'h1',
          html: 'Smarter typed',
          before: 'Fast',
          scripted: true,
        },
      });
      expect(html()).toBe(before);
      expect(refused).toEqual([{ kind: 'scripted' }]);
      dispose();
    }));

  it('loads the frame again when typed markup reads back otherwise', () =>
    createRoot((dispose) => {
      // A line typed with Enter puts a block in the paragraph, which closes it.
      const { editing, html } = editPage('<p>Hello</p><p>Next</p>');
      editing.onEdit({
        content: {
          path: [0],
          tag: 'p',
          html: 'Hello<div>World</div>',
          before: 'Hello',
          scripted: false,
        },
      });
      expect(html()).toContain('World');
      expect(editing.inPlace()).toBe(false);

      // Plain typing is kept where the frame shows it.
      editing.onEdit({
        content: {
          path: [1],
          tag: 'div',
          html: 'Worlds',
          before: 'World',
          scripted: false,
        },
      });
      expect(html()).toContain('<div>Worlds</div>');
      expect(editing.inPlace()).toBe(true);
      dispose();
    }));

  it("retypes a slide's text whose styles and revealed fragments the frame spells its own way", () =>
    createRoot((dispose) => {
      const { editing, html, refused } = editSource(
        '<section><ul><li class="fragment" style="margin-top:4px;margin:0;color:red">One</li></ul></section>'
      );
      const shown = (words: string) =>
        `<li class="fragment visible current-fragment" style="margin: 0px; color: red;" data-macro-at="0.0">${words}</li>`;
      editing.onEdit({
        content: {
          path: [0],
          tag: 'ul',
          html: shown('One more'),
          before: shown('One'),
          scripted: false,
        },
      });
      expect(refused).toEqual([]);
      // What reveals the fragment is the runtime's, not the source's.
      expect(html()).toContain(
        '<ul><li class="fragment" style="margin: 0px; color: red;">One more</li></ul>'
      );
      expect(editing.inPlace()).toBe(true);
      dispose();
    }));

  it('refuses retyped text holding a style a script set', () =>
    createRoot((dispose) => {
      const { editing, refused } = editPage('<p>Fade <em>in</em></p>');
      editing.onEdit({
        content: {
          path: [0],
          tag: 'p',
          html: 'Fade <em style="opacity: 0.4;">in slowly</em>',
          before: 'Fade <em style="opacity: 0.4;">in</em>',
          scripted: false,
        },
      });
      expect(refused).toEqual([{ kind: 'scripted' }]);
      dispose();
    }));

  it('keeps a held image through a new style and description, and puts the upload in it', () =>
    createRoot((dispose) => {
      const { editing, html, pick } = editPage(
        '<img src="first.png" alt="First"><img src="second.png" alt="Second">'
      );
      pick([0], 'img');
      const target = editing.target();
      expect(target).toBeDefined();

      editing.setStyle('width', '120px');
      editing.setAttribute('alt', 'A described first');
      expect(editing.setAttributeAt(target!, 'src', 'new.png')).toBe('placed');
      expect(html()).toContain('src="new.png" alt="A described first"');
      expect(html()).toContain('src="second.png" alt="Second"');
      dispose();
    }));

  it('keeps the later of two uploads for one image, whichever ends first', () =>
    createRoot((dispose) => {
      const { editing, html, pick } = editPage(
        '<img src="first.png" alt=""><img src="second.png" alt="">'
      );
      pick([0], 'img');
      const target = editing.target();
      expect(target).toBeDefined();
      const earlier = editing.start(target!);
      const later = editing.start(target!);

      expect(editing.setAttributeAt(later, 'src', 'two.png')).toBe('placed');
      expect(editing.setAttributeAt(earlier, 'src', 'one.png')).toBe(
        'superseded'
      );
      expect(html()).toContain(
        '<img src="two.png" alt=""><img src="second.png"'
      );
      expect(html()).not.toContain('one.png');
      dispose();
    }));

  it('does not put an upload in the image that took a deleted one’s place', () =>
    createRoot((dispose) => {
      const { editing, html, pick } = editPage(
        '<img src="first.png" alt=""><img src="second.png" alt="">'
      );
      pick([0], 'img');
      const target = editing.target();
      expect(target).toBeDefined();

      // Deleted while its replacement uploads: the next image, alike but for
      // the picture it shows, moves up.
      editing.remove();
      expect(html()).not.toContain('first.png');
      expect(editing.setAttributeAt(target!, 'src', 'new.png')).toBe('moved');
      expect(html()).toContain('src="second.png"');
      expect(html()).not.toContain('new.png');
      dispose();
    }));
});
