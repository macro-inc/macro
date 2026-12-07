/** A shared component the bundle leaves out, and why. */
export type SkippedComponent = {
  /** The component's export under `components/ui`. */
  component: string;
  reason: string;
};
