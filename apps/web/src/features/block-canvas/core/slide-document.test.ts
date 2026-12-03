import { describe, expect, it } from 'vitest';
import {
  DECK_STYLE,
  deckStyleName,
  isSlideSource,
  slideDeckStyle,
  slideFragmentSteps,
  slideNotes,
  slideTitle,
  slideTransition,
  withDeckStyle,
  withSlideId,
  withSlideNotes,
  withSlideTransition,
} from './slide-document';

const SLIDE =
  '<section id="one" class="slide"><p>Lede</p><h2>The title</h2><aside>Say this</aside></section>';

describe('slide documents', () => {
  it('recognises a slide by its section', () => {
    expect(isSlideSource(SLIDE)).toBe(true);
    expect(isSlideSource('<!doctype html><html><body>Page</body></html>')).toBe(
      false
    );
  });

  it('reads and replaces speaker notes', () => {
    expect(slideNotes(SLIDE)).toBe('Say this');

    const changed = withSlideNotes(SLIDE, 'New <notes>');
    expect(slideNotes(changed)).toBe('New <notes>');
    expect(changed).toContain('<aside>New &lt;notes&gt;</aside>');

    expect(withSlideNotes(SLIDE, '  ')).not.toContain('<aside>');
  });

  it('names a slide by its first heading, without its notes', () => {
    expect(slideTitle(SLIDE)).toBe('The title');
    expect(
      slideTitle('<section><p>Only  text</p><aside>x</aside></section>')
    ).toBe('Only text');
  });

  it('reads and writes the transition, ignoring unknown ones', () => {
    expect(slideTransition(SLIDE)).toBe('none');

    const faded = withSlideTransition(SLIDE, 'fade');
    expect(slideTransition(faded)).toBe('fade');
    expect(withSlideTransition(faded, 'none')).not.toContain('data-transition');
    expect(slideTransition('<section data-transition="spin"></section>')).toBe(
      'none'
    );
  });

  it('counts fragment steps, one per shared index', () => {
    expect(
      slideFragmentSteps(
        '<section><p class="fragment">a</p><p class="fragment" data-fragment-index="2">b</p><p class="fragment" data-fragment-index="2">c</p><p>d</p></section>'
      )
    ).toBe(2);
    expect(slideFragmentSteps(SLIDE)).toBe(0);
    expect(
      slideFragmentSteps('<div><p class="fragment">not a slide</p></div>')
    ).toBe(0);
  });

  it('gives a copy a safe id and keeps its classes', () => {
    const copy = withSlideId(SLIDE, 'two "x" <y>');
    expect(copy).toContain('id="two--x---y-"');
    expect(copy).toContain('class="slide"');
  });

  it("keeps a second deck's style under a name of its own", () => {
    expect(deckStyleName({}, 'a')).toBe(DECK_STYLE);
    expect(deckStyleName({ deck: 'a' }, 'a')).toBe(DECK_STYLE);
    expect(deckStyleName({ deck: 'a' }, 'b')).toBe('deck-2');
    expect(deckStyleName({ deck: 'a', 'deck-2': 'b' }, 'c')).toBe('deck-3');
    expect(deckStyleName({ deck: 'a', 'deck-2': 'b' }, 'b')).toBe('deck-2');
  });

  it('keeps clear of a name slides use without a library style', () => {
    expect(deckStyleName({}, 'a', ['deck'])).toBe('deck-2');
    expect(deckStyleName({ deck: 'a' }, 'a', ['deck'])).toBe(DECK_STYLE);
  });

  it('names the deck style a slide uses', () => {
    expect(slideDeckStyle(SLIDE)).toBe(DECK_STYLE);
    const second = withDeckStyle(SLIDE, 'deck-2');
    expect(slideDeckStyle(second)).toBe('deck-2');
    expect(withDeckStyle(second, DECK_STYLE)).toBe(SLIDE);
    expect(withDeckStyle(SLIDE, DECK_STYLE)).toBe(SLIDE);
  });
});
