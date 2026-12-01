/**
 * Proof read from the page, never from a model: whether a `Proof` holds on
 * a page as the browser returned it.
 */
import type { Stepped } from '../browser/browse.ts';
import type { Proof } from './kit.ts';
import type { Evidence } from './outcome.ts';

/** What the page shows: its snapshot, or its text when that is all there is. */
const shown = (page: Stepped): string =>
  `${page.title}\n${page.snapshot ?? ''}\n${page.text ?? ''}`.toLowerCase();

/** The snapshot's text fields, lowercased: the lines for textboxes. */
const fieldsOf = (page: Stepped): readonly string[] =>
  (page.snapshot ?? '')
    .split('\n')
    .filter((line) => /\btextbox\b/i.test(line))
    .map((line) => line.toLowerCase());

/** The parts of `proof` that don't hold on `page`, in plain words; empty when it all holds. */
export const unproven = (proof: Proof, page: Stepped): readonly string[] => {
  const url = page.url.toLowerCase();
  const text = shown(page);
  const has = (part: string) => part.toLowerCase();
  const { noField } = proof;
  return [
    ...(proof.urlIncludes !== undefined && !url.includes(has(proof.urlIncludes))
      ? [`the address doesn't contain "${proof.urlIncludes}"`]
      : []),
    ...(proof.urlExcludes !== undefined && url.includes(has(proof.urlExcludes))
      ? [`the address still contains "${proof.urlExcludes}"`]
      : []),
    ...(proof.shows !== undefined && !text.includes(has(proof.shows))
      ? [`the page doesn't show "${proof.shows}"`]
      : []),
    ...(proof.hides !== undefined && text.includes(has(proof.hides))
      ? [`the page still shows "${proof.hides}"`]
      : []),
    ...(noField !== undefined &&
    fieldsOf(page).some((field) => field.includes(has(noField)))
      ? [`the page still has a "${noField}" field`]
      : []),
  ];
};

/** A page as evidence: where it was, never what it said. */
export const evidenceOf = (page: Stepped, note?: string): Evidence => ({
  url: page.url,
  title: page.title,
  ...(note === undefined ? {} : { note }),
});
