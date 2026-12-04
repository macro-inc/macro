export function UserIcon(props: { size?: string }) {
  return (
    <span
      aria-hidden="true"
      class="shrink-0 rounded-full bg-skeleton"
      classList={{
        'size-4': props.size === 'sm',
        'size-5': props.size !== 'sm',
      }}
    />
  );
}
