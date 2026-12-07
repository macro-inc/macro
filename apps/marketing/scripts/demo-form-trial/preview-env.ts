// Integration boundaries for a guest preview. No analytics or account preferences are sent.
export const Telemetry = {
	error: console.error,
	warn: console.warn,
	debug: () => {},
	info: () => {},
	trace: () => {},
};
export const tooltipsEnabled = () => false;
export const monochromeIcons = () => false;
export const DateTimeRangeFields = () => null; // This intake has only text and single-choice fields.

export function makePersisted<T extends readonly unknown[]>(signal: T) {
	return [...signal, null];
}
export function usePending() {}
export function startUiOperation(
	_name: string,
	options: { onFinish?: () => void },
) {
	return {
		run: (task: () => unknown) => task(),
		cancel: () => {},
		finish: () => options.onFinish?.(),
		afterPaint: () => options.onFinish?.(),
	};
}
