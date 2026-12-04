import Foundation

/// Polls the backend ring-status endpoint while a CallKit incoming call is
/// ringing, so the ring can be ended when the user answers on another device
/// (answered elsewhere), declines on another device (declined elsewhere), or
/// the call ends before anyone answers (remote ended). The backend answers
/// `ended` once its ring window (30s) has passed; if no answer resolves the
/// ring by the end of this poller's own window (polls failing, or a backend
/// that refuses them), it resolves as `expired` so the ring never outlasts it.
///
/// All mutable state is main-thread only, matching the coordinator's
/// threading convention; URLSession completion handlers hop to main before
/// touching state. `onResolved` fires at most once and never after `cancel()`.
final class RingStatePoller {
    enum ResolvedStatus {
        case answered
        case declined
        case ended
        /// The poller's window ran out with no answer from the backend.
        case expired
    }

    private struct StatusResponse: Decodable {
        let status: String
    }

    private let uuid: UUID
    private let url: URL
    private let bearerToken: String
    private let interval: TimeInterval
    private let window: TimeInterval
    private let onResolved: (UUID, ResolvedStatus) -> Void
    private let session: URLSession

    private var deadline: Date?
    private var pendingTick: DispatchWorkItem?
    private var pendingExpiry: DispatchWorkItem?
    private var isCancelled = false
    private var isResolved = false

    /// `window` must stay longer than the backend's 30s ring window, so its
    /// `ended` answer normally ends the ring and the expiry is the fallback.
    init(
        uuid: UUID,
        url: URL,
        bearerToken: String,
        interval: TimeInterval = 1.0,
        window: TimeInterval = 60.0,
        onResolved: @escaping (UUID, ResolvedStatus) -> Void
    ) {
        self.uuid = uuid
        self.url = url
        self.bearerToken = bearerToken
        self.interval = interval
        self.window = window
        self.onResolved = onResolved
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 5
        self.session = URLSession(configuration: config)
    }

    /// Main-thread only. Starts polling after one interval.
    func start() {
        guard deadline == nil, !isCancelled else { return }
        deadline = Date().addingTimeInterval(window)
        callKitLog("Ring-status polling started uuid=\(uuid.uuidString)")
        let expiry = DispatchWorkItem { [weak self] in
            self?.expire()
        }
        pendingExpiry = expiry
        DispatchQueue.main.asyncAfter(deadline: .now() + window, execute: expiry)
        scheduleTick()
    }

    /// Main-thread only. Idempotent; `onResolved` never fires afterwards.
    func cancel() {
        guard !isCancelled else { return }
        isCancelled = true
        pendingTick?.cancel()
        pendingTick = nil
        pendingExpiry?.cancel()
        pendingExpiry = nil
        session.invalidateAndCancel()
        callKitLog("Ring-status polling cancelled uuid=\(uuid.uuidString)")
    }

    private func scheduleTick() {
        guard !isCancelled, !isResolved else { return }
        guard let deadline, Date().addingTimeInterval(interval) <= deadline else {
            // No poll fits before the deadline; the expiry ends the ring.
            return
        }
        let work = DispatchWorkItem { [weak self] in
            self?.poll()
        }
        pendingTick = work
        DispatchQueue.main.asyncAfter(deadline: .now() + interval, execute: work)
    }

    private func poll() {
        guard !isCancelled, !isResolved else { return }
        var request = URLRequest(url: url)
        request.setValue("Bearer \(bearerToken)", forHTTPHeaderField: "Authorization")
        let task = session.dataTask(with: request) { [weak self] data, response, error in
            DispatchQueue.main.async {
                self?.handlePollResult(data: data, response: response, error: error)
            }
        }
        task.resume()
    }

    private func handlePollResult(data: Data?, response: URLResponse?, error: Error?) {
        guard !isCancelled, !isResolved else { return }

        if let error {
            callKitLog("Ring-status poll transient error uuid=\(uuid.uuidString) error=\(error.localizedDescription)")
            scheduleTick()
            return
        }

        guard let http = response as? HTTPURLResponse else {
            scheduleTick()
            return
        }

        switch http.statusCode {
        case 200:
            break
        case 401, 403, 404:
            // Invalid token or a backend without the endpoint — retrying
            // cannot succeed; stop polling and let the expiry end the ring.
            callKitLog("Ring-status polling stopped uuid=\(uuid.uuidString) httpStatus=\(http.statusCode)")
            return
        default:
            callKitLog("Ring-status poll transient HTTP error uuid=\(uuid.uuidString) httpStatus=\(http.statusCode)")
            scheduleTick()
            return
        }

        guard let data,
              let decoded = try? JSONDecoder().decode(StatusResponse.self, from: data) else {
            callKitLog("Ring-status poll returned undecodable body uuid=\(uuid.uuidString)")
            scheduleTick()
            return
        }

        switch decoded.status {
        case "answered":
            resolve(.answered)
        case "declined":
            resolve(.declined)
        case "ended":
            resolve(.ended)
        case "ringing":
            scheduleTick()
        default:
            // The status is unvalidated server text; never write it to the public log.
            callKitLog("Ring-status poll returned an unknown status uuid=\(uuid.uuidString)")
            scheduleTick()
        }
    }

    private func expire() {
        guard !isCancelled, !isResolved else { return }
        callKitLog("Ring-status polling window expired uuid=\(uuid.uuidString)")
        resolve(.expired)
    }

    private func resolve(_ status: ResolvedStatus) {
        guard !isCancelled, !isResolved else { return }
        isResolved = true
        pendingTick?.cancel()
        pendingTick = nil
        pendingExpiry?.cancel()
        pendingExpiry = nil
        onResolved(uuid, status)
    }
}
