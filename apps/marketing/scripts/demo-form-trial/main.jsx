import { createSignal, Show } from "solid-js";
import { render } from "solid-js/web";
import { ResultAsync } from "neverthrow";
import { RespondView } from "@websrc/features/block-form/views/respond-view";
import { FormProvider } from "@websrc/features/block-form/context/form-context";
import { RespondFooter } from "@websrc/features/block-form/components/respond/respond-footer";
import { toFormDetail } from "@websrc/features/block-form/queries/form-detail";
import { PublicBookingView } from "@websrc/features/scheduling/views/public-booking-view";
import { BookingReceiptView } from "@websrc/features/scheduling/views/booking-receipt-view";
import "@websrc/features/block-form/demo-request-embed.css";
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
	const [receipt, setReceipt] = createSignal();
	read(base + "/dss/forms/" + schema.form.id)
		.then((value) => setDetail(toFormDetail(value)))
		.catch(() => {});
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
		async book(_profile, _event, request) {
			return {
				token: "local",
				scheduleTimeZone: request.timeZone,
				booking: {
					...request,
					id: request.requestId,
					title: event.title,
					eventTypeId: event.id,
					endsAt: new Date(
						Date.parse(request.startsAt) + event.durationMinutes * 60000,
					).toISOString(),
					status: event.requiresConfirmation ? "pending" : "confirmed",
					attendance: "unknown",
					hosts: [],
					location: event.location || "Macro call",
					rescheduleCount: 0,
					rescheduledAt: null,
				},
			};
		},
	};
	return (
		<FormProvider value={context}>
			<main class="demo-request-respond h-dvh min-h-0 overflow-y-auto overscroll-contain bg-canvas-base text-ink">
				<Show
					when={calendar()}
					fallback={
						<>
							<RespondView
								detail={detail()}
								compact={false}
								refetch={async () => true}
							/>
							<RespondFooter />
						</>
					}
				>
					<Show
						when={receipt()}
						fallback={
							<PublicBookingView
								embedded
								profile={profile}
								event={event}
								source={source}
								onEvent={() => {}}
								onReceipt={setReceipt}
							/>
						}
					>
						<BookingReceiptView
							embedded
							receipt={receipt()}
							onRetry={() => {}}
							cancel={async () => {
								const booking = { ...receipt().booking, status: "cancelled" };
								setReceipt({ ...receipt(), booking });
								return booking;
							}}
							loadSlots={(date, zone) =>
								source.slots(profile.id, event.id, date, zone)
							}
							reschedule={async (startsAt) =>
								setReceipt({
									...receipt(),
									booking: {
										...receipt().booking,
										startsAt,
										endsAt: new Date(
											Date.parse(startsAt) + event.durationMinutes * 60000,
										).toISOString(),
										rescheduleCount: receipt().booking.rescheduleCount + 1,
										rescheduledAt: new Date().toISOString(),
									},
								})
							}
						/>
					</Show>
				</Show>
			</main>
		</FormProvider>
	);
}
render(() => <App />, document.getElementById("root"));
