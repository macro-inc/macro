import { zipSync } from 'fflate';

/**
 * Synthetic projects in the shape Claude's slide decks and design canvases
 * download as: neutral text, generated so a test can ask for as many slides
 * or artboards as it needs.
 */

export type ProjectFiles = Record<string, string>;

const TOPICS = [
  'Planning',
  'Research',
  'Design',
  'Build',
  'Review',
  'Launch',
  'Support',
  'Learn',
];

const topic = (index: number) => TOPICS[index % TOPICS.length]!;

/** One slide of each kind a deck uses, cycling: title, list, steps, quote. */
function deckSlide(index: number) {
  const id = `slide-${index + 1}`;
  const notes = `<aside>Notes for slide ${index + 1}.</aside>`;
  const kinds = [
    `<section id="${id}" data-transition="fade">
<p class="eyebrow">PART ${index + 1}</p>
<h1>${topic(index)} together</h1>
<p class="lede">A short line that says what this part covers.</p>
${notes}
</section>`,
    `<section id="${id}">
<h2>${topic(index)}: three things</h2>
<ul class="points">
<li>The first point, in plain words.</li>
<li>The second point, a little longer than the first one.</li>
<li>The third point.</li>
</ul>
${notes}
</section>`,
    `<section id="${id}" data-transition="push">
<h2>${topic(index)} in steps</h2>
<div class="steps">
<p class="fragment">One: agree on the goal.</p>
<p class="fragment">Two: try the smallest thing.</p>
<p class="fragment">Three: keep what works.</p>
</div>
${notes}
</section>`,
    `<section id="${id}" class="quote" style="background: #1f2a44">
<blockquote>“Small steps, taken often, go a long way.”</blockquote>
<p class="lede">On ${topic(index).toLowerCase()}</p>
${notes}
</section>`,
  ];
  return { id, html: kinds[index % kinds.length]! };
}

const DECK_CSS = `section { padding: 120px; background: #0b0b0c; color: #e6e6e6; font-family: 'Inter', Arial, sans-serif; }
h1 { font-family: 'Roboto Slab', Georgia, serif; font-weight: 320; font-size: 112px; line-height: 1.05; color: #ffffff; margin: 0; }
h2 { font-family: 'Roboto Slab', Georgia, serif; font-weight: 320; font-size: 64px; color: #ffffff; margin: 0 0 48px; }
.eyebrow { font-size: 22px; letter-spacing: 4px; color: #8a96e6; }
.lede { font-size: 34px; color: #b8b8b8; max-width: 1200px; }
.points li { font-size: 36px; margin: 16px 0; }
.steps p { font-size: 40px; }
.quote blockquote { font-family: 'Roboto Slab', Georgia, serif; font-size: 72px; margin: 0; color: #ffffff; }
`;

/** A slide deck project with `count` slides, under the stylesheet `css`. */
export function syntheticDeck(
  count: number,
  title = 'Synthetic deck',
  css = DECK_CSS
) {
  const slides = Array.from({ length: count }, (_, index) => deckSlide(index));
  const files: ProjectFiles = {
    'project/deck.json': JSON.stringify({
      v: 5,
      title,
      format: { v: 1, shared: ['project/deck.css'] },
      faces: {
        'roboto-slab': {
          family: 'Roboto Slab',
          href: 'https://fonts.googleapis.com/css2?family=Roboto+Slab:wght@300..400&display=swap',
        },
      },
      order: slides.map((slide) => slide.id),
    }),
    'project/deck.css': css,
  };
  for (const slide of slides)
    files[`project/slides/${slide.id}.html`] = slide.html;
  return { files, slideIds: slides.map((slide) => slide.id) };
}

/** A component that other boards import: a card with a title and a colour. */
const CARD_COMPONENT = `<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Card</title></head>
<body>
<x-dc>
<div style="width: 100%; height: {{h}}px; box-sizing: border-box; padding: 64px; background: {{bg}}; color: #ffffff; font-family: Arial, sans-serif; display: flex; flex-direction: column; justify-content: space-between">
<p style="margin: 0; font-size: 28px; letter-spacing: 3px">{{eyebrow}}</p>
<h1 style="margin: 0; font-size: 96px; line-height: 1.05">{{title}}</h1>
<p style="margin: 0; font-size: 32px">Fixed footer text</p>
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":1080,"height":1350}}'>
class Component extends DCLogic {
renderVals() {
return {
h: this.props.h ?? 1350,
bg: this.props.bg ?? '#222222',
eyebrow: (this.props.eyebrow ?? 'CARD').toUpperCase(),
title: this.props.title ?? 'Untitled',
};
}
}
</script>
</body>
</html>`;

const BACKGROUNDS = ['#24324f', '#3b2348', '#1f3d36', '#4a2f1d', '#2b2b2b'];

/** A board that imports the card at its own size. */
function designBoard(index: number, height: number) {
  return `<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Board ${index + 1}</title></head>
<body>
<x-dc>
<helmet><style>body{margin:0}</style></helmet>
<div style="width: 1080px; height: ${height}px; overflow: hidden">
<dc-import name="Card" h="${height}" bg="${BACKGROUNDS[index % BACKGROUNDS.length]}" eyebrow="${topic(index)}" title="Board ${index + 1}"></dc-import>
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":1080,"height":${height}}}'>
class Component extends DCLogic {
renderVals() {
return {};
}
}
</script>
</body>
</html>`;
}

/**
 * A design canvas project with `count` boards, alternating 4:5 and 9:16, in
 * rows of eight under one heading per row, plus the card they import.
 */
export function syntheticDesign(count: number, title = 'Synthetic canvas') {
  const boards: Record<string, Record<string, unknown>> = {};
  const notes: Record<string, Record<string, unknown>> = {};
  const files: ProjectFiles = { 'project/Card.dc.html': CARD_COMPONENT };
  const perRow = 8;
  const rowHeight = 2400;

  for (let index = 0; index < count; index += 1) {
    const row = Math.floor(index / perRow);
    const height = index % 2 ? 1920 : 1350;
    const path = `Board${String(index + 1).padStart(3, '0')}.dc.html`;
    files[`project/${path}`] = designBoard(index, height);
    boards[path] = {
      x: (index % perRow) * 1280,
      y: row * rowHeight,
      w: 1080,
      h: height,
      title: `Board ${index + 1} · ${topic(index)}`,
    };
    if (index % perRow === 0)
      notes[`t${row}`] = {
        kind: 'title1',
        text: `Row ${row + 1}`,
        x: 0,
        y: row * rowHeight - 300,
      };
  }
  boards['Card.dc.html'] = { x: -1400, y: 0, w: 1080, h: 1350, title: 'Card' };

  files['project/canvas.json'] = JSON.stringify({
    v: 1,
    title,
    boards,
    order: Object.keys(boards),
    notes,
  });
  return {
    files,
    boardTitles: Object.values(boards).map((board) => board.title),
  };
}

/** The project as the zip it downloads as. */
export function zipProject(files: ProjectFiles): Buffer {
  const encoder = new TextEncoder();
  return Buffer.from(
    zipSync(
      Object.fromEntries(
        Object.entries(files).map(([path, text]) => [
          path,
          encoder.encode(text),
        ])
      )
    )
  );
}
