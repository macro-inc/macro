import { createSignal, Show } from "solid-js";
import { render } from "solid-js/web";
import { ResultAsync, okAsync } from "neverthrow";
import { RespondView } from "@websrc/features/block-form/views/respond-view";
import { FormProvider } from "@websrc/features/block-form/context/form-context";
import { toFormDetail } from "@websrc/features/block-form/queries/form-detail";
import { BookingPicker } from "@websrc/features/scheduling/components/booking-picker";
import { qualifiesForDemo } from "@websrc/features/block-form/core/demo-request";
import schema from "./trial-schema.json";
import { event, profile } from "./fixtures.json";
import "./native-theme.css";

const base = "https://gateway.macro.com";
async function read(url) {
	const response = await fetch(url, {
		credentials: "omit",
		referrerPolicy: "no-referrer",
		signal: AbortSignal.timeout(3500),
	});
	if (!response.ok) throw Error("Cannot read the public resource");
	return response.json();
}
function App() {
	const [detail, setDetail] = createSignal(toFormDetail(schema));
	const [calendar, setCalendar] = createSignal(false);
	const [savedCopy, setSavedCopy] = createSignal(false);
	read(base + "/dss/forms/" + schema.form.id)
		.then((value) => setDetail(toFormDetail(value)))
		.catch(() => setSavedCopy(true));
	// No response or booking writes in the off-domain preview.
	const context = {
		viewer: { userId: () => undefined },
		ui: {},
		branding: { imageUrl: () => undefined },
		notify: { failure: console.warn },
		responses: {
			createMine: () => ({
				response: () => null,
				failure: () => undefined,
				refetch: async () => true,
			}),
			submit: (_id, answers) =>
				ResultAsync.fromPromise(qualifiesForDemo(answers), () => ({
					message: "Please try again.",
				})).map((eligible) => {
					if (eligible) setCalendar(true);
					return {
						kind: "submitted",
						responseId: "browser-preview",
						booking: null,
					};
				}),
		},
	};
	const source = {
		async slots(profileId, eventId, date, timeZone) {
			const query = new URLSearchParams({ date, timeZone });
			const result = await read(
				base +
					"/calendar/scheduling/public/" +
					profileId +
					"/" +
					eventId +
					"/slots?" +
					query,
			);
			return result.slots;
		},
		book: async () => {
			throw Error("Booking is disabled in preview");
		},
	};
	return (
		<FormProvider value={context}>
			<main class="h-dvh min-h-0 overflow-y-auto overscroll-contain bg-canvas-base text-ink">
				<Show
					when={calendar()}
					fallback={
						<RespondView
							header={
								<span class="text-xs text-ink-muted">
									Preview · responses won’t be saved
									{savedCopy() ? " · saved form version" : ""}
								</span>
							}
							detail={detail()}
							compact={false}
							refetch={async () => true}
						/>
					}
				>
					<section class="mx-auto max-w-3xl p-5">
						<BookingPicker
							profile={profile}
							event={event}
							source={source}
							preview
							onReceipt={() => {}}
						/>
					</section>
				</Show>
			</main>
		</FormProvider>
	);
}
render(() => <App />, document.getElementById("root"));
