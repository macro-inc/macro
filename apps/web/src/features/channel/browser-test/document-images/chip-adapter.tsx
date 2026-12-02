// Stands in for `@core/component/ItemPreview` in the image-document fixture:
// each attachment chip is a chip-sized box with the file's name. The rest of
// the module is the real one.
export * from '../../../../lib/core/component/ItemPreview';

export function ItemPreview(props: { id: string }) {
  return (
    <span class="inline-flex h-9 items-center rounded-lg border border-edge px-3 text-sm">
      {props.id}
    </span>
  );
}
