import { TagDot } from './TagDot';
import { useTagOptionById } from './tag-sets-context';

/** A tag option's dot in its own color, read from the nearest tag sets provider. */
export function TagOptionDot(props: { optionId: string; class?: string }) {
  const optionById = useTagOptionById();
  return (
    <TagDot
      color={optionById().get(props.optionId)?.option.color ?? undefined}
      class={props.class}
    />
  );
}
