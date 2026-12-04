/**
 * Keeps the eval world's stand-ins honest: each one takes the same input and
 * returns the same type as the teammate's real function of that name, so a
 * change to a real signature breaks the build here instead of letting the
 * eval measure a surface the teammate no longer has.
 */

type Equal<Left, Right> =
  (<Probe>() => Probe extends Left ? 1 : 2) extends <
    Probe,
  >() => Probe extends Right ? 1 : 2
    ? true
    : false;

/** Everything a function takes after its context. */
type Inputs<Function> = Function extends (
  context: never,
  ...rest: infer Rest
) => unknown
  ? Rest
  : never;

type Output<Function> = Function extends (...args: never[]) => infer Result
  ? Result
  : never;

/** Each stand-in, or a type naming how it drifted from the real one. */
export type Mirrors<Real, Fakes> = {
  readonly [Name in keyof Fakes]: Name extends keyof Real
    ? Equal<Inputs<Fakes[Name]>, Inputs<Real[Name]>> extends true
      ? Equal<Output<Fakes[Name]>, Output<Real[Name]>> extends true
        ? Fakes[Name]
        : { readonly drifted: 'return type'; readonly name: Name }
      : { readonly drifted: 'input'; readonly name: Name }
    : {
        readonly drifted: 'no real function of this name';
        readonly name: Name;
      };
};

/**
 * `mirror<typeof real>()({ fake, ... })`: the stand-ins, checked against the
 * real module's exports of the same names.
 */
export const mirror =
  <Real>() =>
  <Fakes>(fakes: Fakes & Mirrors<Real, Fakes>): Fakes =>
    fakes;
