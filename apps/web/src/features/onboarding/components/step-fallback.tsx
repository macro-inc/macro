import { Skeleton } from '@ui/components/Skeleton';

/** A step while its data is on its way: heading, a sentence, and the CTA. */
export function StepFallback(props: { label?: string }) {
  return (
    <Skeleton.Root
      label={props.label ?? 'Loading setup'}
      class="flex flex-col items-center gap-3 py-10"
    >
      <Skeleton.Line size="title" width={240} class="max-w-full" />
      <Skeleton.Text
        lines={2}
        size="sm"
        widths={[320, 220]}
        class="max-w-full items-center"
      />
      <Skeleton.Box radius="full" class="mt-3 h-10 w-48" />
    </Skeleton.Root>
  );
}
