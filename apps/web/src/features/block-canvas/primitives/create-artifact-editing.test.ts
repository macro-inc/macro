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

const page = (body: string): ArtifactItem => ({
  id: 'page',
  type: 'artifact',
  placement: { parentId: 'scene-root', sortKey: ORDER },
  transform: translation(0, 0),
  appearance: { fill: 'transparent', stroke: 'transparent' },
  geometry: {
    title: '',
    html: `<!doctype html>\n<html><head></head><body>${body}</body></html>`,
    width: 800,
    height: 600,
    designWidth: 800,
    designHeight: 600,
    presentOrder: ORDER,
  },
});

/** Editing over one page whose changes land in a signal, as a canvas's do. */
function editPage(body: string) {
  const [item, setItem] = createSignal(page(body));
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

describe('artifact element editing', () => {
  it('writes retyped text to the element the frame retyped', () =>
    createRoot((dispose) => {
      const { editing, html } = editPage('<h1>Title</h1><p>Body</p>');
      editing.onEdit({
        content: { path: [0], tag: 'h1', html: 'New title', before: 'Title' },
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
        content: { path: [1], tag: 'h1', html: 'New title', before: 'Title' },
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
        },
      });
      expect(html()).toBe(before);
      expect(refused).toEqual([{ kind: 'scripted' }]);
      dispose();
    }));

  it('retypes text whose styles and revealed fragments the frame spells its own way', () =>
    createRoot((dispose) => {
      const { editing, html, refused } = editPage(
        '<ul><li class="fragment" style="color:red">One</li></ul>'
      );
      editing.onEdit({
        content: {
          path: [0],
          tag: 'ul',
          html: '<li class="fragment visible current-fragment" style="color: red;" data-macro-at="0.0">One more</li>',
          before:
            '<li class="fragment visible current-fragment" style="color: red;" data-macro-at="0.0">One</li>',
        },
      });
      expect(refused).toEqual([]);
      expect(html()).toContain('One more</li></ul>');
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
