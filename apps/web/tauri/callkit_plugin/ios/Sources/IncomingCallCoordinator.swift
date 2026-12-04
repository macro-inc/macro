import AVFAudio
import CallKit
import Foundation
import PushKit

private let enableNativeLiveKitAnswer = true

/// PushKit + CallKit coordinator. Mutable state is main-queue only.
final class IncomingCallCoordinator: NSObject, CXProviderDelegate, PKPushRegistryDelegate, @unchecked Sendable {
    private let mediaSessionProvider: () -> NativeLiveKitCallSession
    private let existingMediaSession: () -> NativeLiveKitCallSession?
    private let onVoipTokenUpdated: (String) -> Void
    private let onCallAnswered: (AnsweredCall) -> Void
    private let onCallEnded: (String) -> Void

    private var provider: CXProvider!
    private var providerConfiguration: CXProviderConfiguration!
    private let callController = CXCallController()
    private var registry: PKPushRegistry!

    private var pendingCalls: [UUID: PendingCallInfo] = [:]
    private var pendingCallTokens: [UUID: PendingCallToken] = [:]
    /// Ring-status URLs from VoIP payloads, kept while the call is ringing so
    /// a decline on this device can be reported with the same credential.
    private var pendingRingStatusUrls: [UUID: String] = [:]
    private var ringPollers: [UUID: RingStatePoller] = [:]
    private var activeCallUUID: UUID?
    private var activeNativeMediaUUID: UUID?
    private var isCallKitAudioSessionActive = false
    private var outgoingCallUUIDs: Set<UUID> = []
    private var reportedConnectedOutgoingCallUUIDs: Set<UUID> = []
    private var cachedVoipToken: String?
    private var pendingAnsweredCall: AnsweredCall?
    private var pendingEndCallCompletions: [UUID: [() -> Void]] = [:]

    init(
        mediaSession: @escaping () -> NativeLiveKitCallSession,
        existingMediaSession: @escaping () -> NativeLiveKitCallSession?,
        onVoipTokenUpdated: @escaping (String) -> Void,
        onCallAnswered: @escaping (AnsweredCall) -> Void,
        onCallEnded: @escaping (String) -> Void
    ) {
        self.mediaSessionProvider = mediaSession
        self.existingMediaSession = existingMediaSession
        self.onVoipTokenUpdated = onVoipTokenUpdated
        self.onCallAnswered = onCallAnswered
        self.onCallEnded = onCallEnded
    }

    /// UUID of the call the media session is currently running, independent of
    /// this coordinator's own call pointers. Ending a call must key off the
    /// session itself so a corrupted/cleared `activeCallUUID` can never orphan
    /// a live LiveKit room (stuck drawer, call audio that cannot be hung up).
    /// Main-queue only, like the rest of the coordinator's state: the plugin's
    /// `mediaSession` property and the session's snapshot are main-confined.
    private func mediaSessionCallUUID() -> UUID? {
        guard let snapshot = existingMediaSession()?.currentSnapshot() else { return nil }
        return UUID(uuidString: snapshot.callId)
    }

    private func isNativeMediaCall(_ uuid: UUID) -> Bool {
        activeNativeMediaUUID == uuid || mediaSessionCallUUID() == uuid
    }

    /// Whether any native media is running, regardless of which call the
    /// coordinator's pointer names. Cleanup and audio hand-off paths must reach
    /// a live session even when the pointer was cleared by an earlier failure.
    private func hasActiveNativeMedia() -> Bool {
        activeNativeMediaUUID != nil || mediaSessionCallUUID() != nil
    }

    func load() {
        callKitLog("Loading PushKit/CallKit coordinator")
        let config = makeProviderConfiguration()

        providerConfiguration = config
        provider = CXProvider(configuration: config)
        provider.setDelegate(self, queue: .main)

        registry = PKPushRegistry(queue: .main)
        registry.delegate = self
        registry.desiredPushTypes = [.voIP]
        callKitLog("PushKit registry configured for VoIP pushes")
    }

    func getVoipToken() -> String? {
        cachedVoipToken
    }

    func drainPendingAnsweredCall() -> AnsweredCall? {
        let answeredCall = pendingAnsweredCall
        pendingAnsweredCall = nil
        return answeredCall
    }

    func startOutgoingCall(
        uuid: UUID,
        channelId: String,
        channelName: String?,
        callerName: String?,
        serverUrl: String,
        token: String,
        completion: @escaping (Error?) -> Void
    ) {
        if let activeCallUUID, activeCallUUID != uuid {
            callKitLog("startOutgoingCall rejected; active call already exists activeUuid=\(activeCallUUID.uuidString) requestedUuid=\(uuid.uuidString)")
            completion(NSError(
                domain: "CallKitPlugin",
                code: 1,
                userInfo: [NSLocalizedDescriptionKey: "A CallKit call is already active"]
            ))
            return
        }

        let title = channelName?.trimmingCharacters(in: .whitespacesAndNewlines)
        let displayTitle = title?.isEmpty == false ? title : nil
        let isAnsweringPendingIncomingCall = activeCallUUID == uuid
            && pendingCalls[uuid] != nil
            && !outgoingCallUUIDs.contains(uuid)

        // JS can re-request the call that is already running (e.g. a webview
        // reload raced the active-call snapshot and the join flow fetched a
        // token for the same call). Requesting a duplicate CXStartCallAction
        // would fail and its cleanup would orphan the live media session, so
        // report success and resync the call pointers to the running call.
        let sessionCallUUID = mediaSessionCallUUID()
        if !isAnsweringPendingIncomingCall,
           activeCallUUID == uuid || sessionCallUUID == uuid {
            callKitLog("startOutgoingCall ignored; call already running uuid=\(uuid.uuidString) channelId=\(channelId)")
            activeCallUUID = uuid
            if sessionCallUUID == uuid {
                activeNativeMediaUUID = uuid
            }
            completion(nil)
            return
        }

        pendingCalls[uuid] = PendingCallInfo(
            channelId: channelId,
            channelName: displayTitle,
            callerName: callerName
        )
        pendingCallTokens[uuid] = PendingCallToken(serverUrl: serverUrl, token: token)

        if isAnsweringPendingIncomingCall {
            activeNativeMediaUUID = uuid
            let mediaSession = mediaSessionProvider()
            mediaSession.setChannelTitle(displayTitle)
            mediaSession.prepareForCallKitAudio()
            activateNativeMediaAudioIfNeeded(reason: "JS answer prepared")
            let action = CXAnswerCallAction(call: uuid)
            let transaction = CXTransaction(action: action)
            callKitLog("Requesting CXAnswerCallAction from JS uuid=\(uuid.uuidString) channelId=\(channelId)")
            callController.request(transaction) { error in
                DispatchQueue.main.async {
                    if let error {
                        callKitLog("JS CXAnswerCallAction request failed uuid=\(uuid.uuidString) error=\(error)", level: .error)
                        if self.activeNativeMediaUUID == uuid {
                            self.activeNativeMediaUUID = nil
                        }
                    } else {
                        callKitLog("JS CXAnswerCallAction request accepted uuid=\(uuid.uuidString)")
                    }
                    completion(error)
                }
            }
            return
        }

        activeCallUUID = uuid
        activeNativeMediaUUID = uuid
        outgoingCallUUIDs.insert(uuid)
        reportedConnectedOutgoingCallUUIDs.remove(uuid)
        let mediaSession = mediaSessionProvider()
        mediaSession.setChannelTitle(displayTitle)
        mediaSession.prepareForCallKitAudio()
        activateNativeMediaAudioIfNeeded(reason: "outgoing call prepared")

        let handle = CXHandle(type: .generic, value: displayTitle ?? channelId)
        let action = CXStartCallAction(call: uuid, handle: handle)
        action.isVideo = true
        let transaction = CXTransaction(action: action)
        callKitLog("Requesting CXStartCallAction uuid=\(uuid.uuidString) channelId=\(channelId)")
        callController.request(transaction) { [weak self] error in
            DispatchQueue.main.async {
                if let error {
                    callKitLog("CXStartCallAction request failed uuid=\(uuid.uuidString) error=\(error)", level: .error)
                    self?.clearCallState(uuid: uuid)
                } else {
                    callKitLog("CXStartCallAction request accepted uuid=\(uuid.uuidString)")
                }
                completion(error)
            }
        }
    }

    func reportNativeCallConnected(uuid: UUID) {
        guard activeNativeMediaUUID == uuid, outgoingCallUUIDs.contains(uuid) else { return }
        guard !reportedConnectedOutgoingCallUUIDs.contains(uuid) else { return }
        reportedConnectedOutgoingCallUUIDs.insert(uuid)
        callKitLog("Reporting outgoing call connected uuid=\(uuid.uuidString)")
        provider.reportOutgoingCall(with: uuid, connectedAt: Date())
    }

    func endActiveCall(completion: @escaping () -> Void) {
        // Fall back to the media session's own call so a desynced/cleared
        // activeCallUUID cannot leave a live room (and its drawer) unreachable
        // from the app's leave button.
        let sessionCallUUID = mediaSessionCallUUID()
        guard let uuid = activeCallUUID ?? sessionCallUUID else {
            callKitLog("endActiveCall requested with no active CallKit UUID or media session")
            completion()
            return
        }

        // If the pointer and the session disagree, end the session's call too —
        // the pointer alone must never strand a live room.
        if let sessionCallUUID, sessionCallUUID != uuid {
            callKitLog("endActiveCall also ending media session call uuid=\(sessionCallUUID.uuidString)")
            requestEndCall(uuid: sessionCallUUID)
        }

        callKitLog("endActiveCall requesting CXEndCallAction uuid=\(uuid.uuidString)")
        appendPendingEndCallCompletion(uuid: uuid, completion)
        requestEndCall(uuid: uuid) { [weak self] error in
            guard let self else {
                completion()
                return
            }
            self.onMain {
                if error != nil {
                    callKitLog("CXEndCallAction failed; clearing local state uuid=\(uuid.uuidString)", level: .error)
                    self.clearCallStateAndDisconnectMediaIfNeeded(uuid: uuid)
                    return
                }

                DispatchQueue.main.asyncAfter(deadline: .now() + 5) { [weak self] in
                    guard let self else { return }
                    guard self.pendingEndCallCompletions[uuid]?.isEmpty == false else { return }
                    callKitLog("Timed out waiting for CXEndCallAction provider callback; completing JS endActiveCall uuid=\(uuid.uuidString)")
                    self.clearCallStateAndDisconnectMediaIfNeeded(uuid: uuid)
                }
            }
        }
    }

    func requestEndCall(uuid: UUID) {
        callKitLog("requestEndCall uuid=\(uuid.uuidString)")
        requestEndCall(uuid: uuid) { [weak self] error in
            guard let self, error != nil else { return }
            self.onMain {
                callKitLog("requestEndCall failed; disconnecting media session uuid=\(uuid.uuidString)", level: .error)
                self.clearCallStateAndDisconnectMediaIfNeeded(uuid: uuid)
            }
        }
    }

    private func clearCallStateAndDisconnectMediaIfNeeded(uuid: UUID) {
        let shouldDisconnectNativeMedia = isNativeMediaCall(uuid)
        clearCallState(uuid: uuid)
        if shouldDisconnectNativeMedia {
            let mediaSession = mediaSessionProvider()
            Task {
                await mediaSession.disconnect()
            }
        }
    }

    func handleApplicationWillTerminate() {
        stopAllRingStatePolling()
        guard let uuid = activeCallUUID ?? mediaSessionCallUUID() else {
            callKitLog("Application terminating with no active CallKit call")
            return
        }

        callKitLog("Application terminating with active CallKit call uuid=\(uuid.uuidString)")
        if hasActiveNativeMedia() {
            mediaSessionProvider().disconnectForAppTermination()
        }
        provider.reportCall(with: uuid, endedAt: Date(), reason: .remoteEnded)
        clearCallState(uuid: uuid)
    }

    private func requestEndCall(uuid: UUID, completion: @escaping (Error?) -> Void) {
        let transaction = CXTransaction(action: CXEndCallAction(call: uuid))
        callController.request(transaction) { error in
            if let error {
                callKitLog("CXEndCallAction request failed: \(error)", level: .error)
            }
            completion(error)
        }
    }

    func pushRegistry(
        _ registry: PKPushRegistry,
        didUpdate pushCredentials: PKPushCredentials,
        for type: PKPushType
    ) {
        guard type == .voIP else { return }
        let token = pushCredentials.token.map { String(format: "%02.2hhx", $0) }.joined()
        cachedVoipToken = token
        callKitLog("VoIP token updated byteLength=\(pushCredentials.token.count)")
        onVoipTokenUpdated(token)
    }

    func pushRegistry(
        _ registry: PKPushRegistry,
        didReceiveIncomingPushWith payload: PKPushPayload,
        for type: PKPushType,
        completion: @escaping () -> Void
    ) {
        guard type == .voIP else {
            completion()
            return
        }

        let dict = payload.dictionaryPayload
        let channelId = dict["channelId"] as? String ?? ""
        let channelName = dict["channelName"] as? String
        let callerName = dict["callerName"] as? String ?? "Incoming Call"
        let callIdString = dict["callId"] as? String ?? ""
        let livekitServerUrl = dict["livekitServerUrl"] as? String
        let livekitToken = dict["livekitToken"] as? String
        let ringStatusUrl = dict["ringStatusUrl"] as? String
        let hasNativeCredentials = livekitServerUrl != nil && livekitToken != nil
        callKitLog("Received VoIP push callId=\(callIdString) channelId=\(channelId) hasChannelName=\(channelName != nil) hasNativeCredentials=\(hasNativeCredentials)")

        guard let uuid = UUID(uuidString: callIdString) else {
            // PushKit requires every VoIP push to be reported to CallKit.
            let safePayloadKeys = dict.keys
                .compactMap { $0 as? String }
                .filter { $0 != "livekitServerUrl" && $0 != "livekitToken" }
                .sorted()
            callKitLog("Invalid callId '\(callIdString)' in VoIP payload; keys=\(safePayloadKeys)")
            let fallbackUUID = UUID()
            applyProviderConfiguration(reason: "invalid incoming call report")
            provider.reportNewIncomingCall(with: fallbackUUID, update: CXCallUpdate()) { [weak self] _ in
                self?.provider.reportCall(with: fallbackUUID, endedAt: nil, reason: .failed)
                completion()
            }
            return
        }

        // Copy keys before mutating; Dictionary.Keys is a live view. Never
        // sweep the active call: only stale *ringing* calls may be failed.
        for staleUUID in Array(pendingCalls.keys)
        where staleUUID != uuid && staleUUID != activeCallUUID {
            callKitLog("Marking stale pending call failed uuid=\(staleUUID.uuidString)")
            provider.reportCall(with: staleUUID, endedAt: nil, reason: .failed)
            pendingCalls.removeValue(forKey: staleUUID)
            pendingCallTokens.removeValue(forKey: staleUUID)
            pendingRingStatusUrls.removeValue(forKey: staleUUID)
            stopRingStatePolling(uuid: staleUUID)
        }

        pendingCalls[uuid] = PendingCallInfo(
            channelId: channelId,
            channelName: channelName,
            callerName: callerName
        )
        if let serverUrl = livekitServerUrl, let token = livekitToken {
            pendingCallTokens[uuid] = PendingCallToken(serverUrl: serverUrl, token: token)
        } else {
            pendingCallTokens.removeValue(forKey: uuid)
            callKitLog("VoIP payload missing native connection credentials; lock-screen answer will not connect natively")
        }
        if let ringStatusUrl {
            pendingRingStatusUrls[uuid] = ringStatusUrl
        } else {
            pendingRingStatusUrls.removeValue(forKey: uuid)
        }
        // A ring must not displace an active call's UUID: every leave path keys
        // off activeCallUUID, and the ring's later cleanup would nil it, leaving
        // the active call impossible to end from the app. The ringing call
        // becomes active only when it is answered.
        if let activeCallUUID {
            if activeCallUUID != uuid {
                callKitLog("Incoming call while another call is active; keeping active uuid=\(activeCallUUID.uuidString) ringing uuid=\(uuid.uuidString)")
            }
        } else {
            activeCallUUID = uuid
        }

        let update = CXCallUpdate()
        update.remoteHandle = CXHandle(type: .generic, value: channelName ?? channelId)
        // CallKit renders localizedCallerName as the headline of the incoming
        // call UI; show the channel so a group call isn't mistaken for a
        // personal call from whoever started it.
        update.localizedCallerName = channelName ?? callerName
        update.hasVideo = true

        // Must happen from the PushKit delegate; otherwise iOS can terminate us.
        applyProviderConfiguration(reason: "incoming call report")
        provider.reportNewIncomingCall(with: uuid, update: update) { [weak self] error in
            if error != nil {
                callKitLog("reportNewIncomingCall failed uuid=\(uuid.uuidString) error=\(String(describing: error))", level: .error)
                self?.pendingCalls.removeValue(forKey: uuid)
                self?.pendingCallTokens.removeValue(forKey: uuid)
                self?.pendingRingStatusUrls.removeValue(forKey: uuid)
                if self?.activeCallUUID == uuid { self?.activeCallUUID = nil }
            } else {
                callKitLog("reportNewIncomingCall succeeded uuid=\(uuid.uuidString)")
                if let ringStatusUrl, let token = livekitToken {
                    self?.startRingStatePolling(uuid: uuid, ringStatusUrl: ringStatusUrl, bearerToken: token)
                }
            }
            completion()
        }
    }

    func providerDidReset(_ provider: CXProvider) {
        callKitLog("CXProvider reset; clearing CallKit and media state")
        stopAllRingStatePolling()
        pendingCalls.removeAll()
        pendingCallTokens.removeAll()
        pendingRingStatusUrls.removeAll()
        activeCallUUID = nil
        isCallKitAudioSessionActive = false
        pendingAnsweredCall = nil
        outgoingCallUUIDs.removeAll()
        reportedConnectedOutgoingCallUUIDs.removeAll()
        completeAllPendingEndCalls()
        if hasActiveNativeMedia() {
            activeNativeMediaUUID = nil
            let mediaSession = mediaSessionProvider()
            Task {
                await mediaSession.disconnect()
            }
        }
    }

    func provider(_ provider: CXProvider, perform action: CXStartCallAction) {
        let uuid = action.callUUID
        callKitLog("CXStartCallAction received uuid=\(uuid.uuidString)")
        guard let pendingCall = pendingCalls[uuid],
              let pendingToken = pendingCallTokens[uuid] else {
            callKitLog("CXStartCallAction failed: no pending call/token uuid=\(uuid.uuidString)", level: .error)
            action.fail()
            clearCallState(uuid: uuid)
            return
        }

        activeCallUUID = uuid
        activeNativeMediaUUID = uuid
        // Consume the pending entries: they exist to hand the call info to this
        // action. Leaving them in `pendingCalls` would let the stale-ring sweep
        // in `didReceiveIncomingPushWith` fail this now-active outgoing call.
        pendingCalls.removeValue(forKey: uuid)
        pendingCallTokens.removeValue(forKey: uuid)
        pendingRingStatusUrls.removeValue(forKey: uuid)
        provider.reportOutgoingCall(with: uuid, startedConnectingAt: Date())
        mediaSessionProvider().prepareForCallKitAudio()
        action.fulfill()
        callKitLog("Fulfilled CXStartCallAction uuid=\(uuid.uuidString)")

        Task { @MainActor [weak self] in
            guard let self else { return }
            guard self.canStartNativeMediaConnect(uuid: uuid) else {
                callKitLog("Skipping outgoing native LiveKit connect; call no longer active uuid=\(uuid.uuidString)")
                return
            }
            let mediaSession = self.mediaSessionProvider()
            mediaSession.setChannelTitle(pendingCall.channelName)
            callKitLog("Starting native LiveKit connect for outgoing call uuid=\(uuid.uuidString) channelId=\(pendingCall.channelId)")
            mediaSession.connect(
                uuid: uuid,
                channelId: pendingCall.channelId,
                serverUrl: pendingToken.serverUrl,
                token: pendingToken.token
            )
        }
    }

    func provider(_ provider: CXProvider, perform action: CXAnswerCallAction) {
        callKitLog("CXAnswerCallAction received uuid=\(action.callUUID.uuidString)")
        stopRingStatePolling(uuid: action.callUUID)
        guard let pendingCall = pendingCalls[action.callUUID] else {
            callKitLog("Answer failed: no pending channel for uuid=\(action.callUUID.uuidString)", level: .error)
            action.fail()
            return
        }
        let channelId = pendingCall.channelId

        let answeredUUID = action.callUUID
        let pendingToken = pendingCallTokens[answeredUUID]
        let shouldConnectNatively = enableNativeLiveKitAnswer && pendingToken != nil
        if shouldConnectNatively {
            activeNativeMediaUUID = answeredUUID
            callKitLog("Scheduling native LiveKit connect for answered call uuid=\(answeredUUID.uuidString) channelId=\(channelId)")
            let mediaSession = mediaSessionProvider()
            mediaSession.setChannelTitle(pendingCall.channelName)
            mediaSession.prepareForCallKitAudio()
        } else if pendingCallTokens[answeredUUID] != nil {
            callKitLog("Native LiveKit answer disabled; JS-driven join required uuid=\(answeredUUID.uuidString)")
        } else {
            callKitLog("No cached LiveKit token for answered call \(answeredUUID.uuidString); JS-driven join required")
        }

        // The answered call is now the active call (a ring no longer claims
        // activeCallUUID on push), so JS can request CXEndCallAction for it.
        // Deliberately unconditional, unlike the ring path: answering displaces
        // any previous active call — the media session switches to the answered
        // call, and with "End & Accept" the old call's CXEndCallAction can
        // arrive in either order relative to this answer.
        activeCallUUID = answeredUUID
        pendingCalls.removeValue(forKey: answeredUUID)
        pendingCallTokens.removeValue(forKey: answeredUUID)
        pendingRingStatusUrls.removeValue(forKey: answeredUUID)

        callKitLog("Fulfilling CXAnswerCallAction uuid=\(answeredUUID.uuidString)")
        applyProviderConfiguration(reason: "answer action fulfillment")
        action.fulfill()
        let answeredCall = AnsweredCall(
            callUUID: answeredUUID,
            channelId: channelId,
            nativeMedia: shouldConnectNatively,
            answeredAtMs: Date().timeIntervalSince1970 * 1000
        )
        pendingAnsweredCall = answeredCall
        callKitLog("Fulfilled CXAnswerCallAction uuid=\(answeredUUID.uuidString) answeredAtMs=\(answeredCall.answeredAtMs)")

        if shouldConnectNatively, let pendingToken {
            Task { @MainActor [weak self] in
                guard let self else { return }
                callKitLog("Native LiveKit connect task started uuid=\(answeredUUID.uuidString)")
                try? await Task.sleep(nanoseconds: 100_000_000)
                guard self.canStartNativeMediaConnect(uuid: answeredUUID) else {
                    callKitLog("Skipping answered native LiveKit connect; call no longer active uuid=\(answeredUUID.uuidString)")
                    return
                }
                let mediaSession = self.mediaSessionProvider()
                mediaSession.setChannelTitle(pendingCall.channelName)
                callKitLog("Starting native LiveKit connect uuid=\(answeredUUID.uuidString) channelId=\(channelId); audio remains gated until CallKit activation")
                mediaSession.connect(
                    uuid: answeredUUID,
                    channelId: channelId,
                    serverUrl: pendingToken.serverUrl,
                    token: pendingToken.token
                )
            }
        }

        DispatchQueue.main.async { [weak self] in
            callKitLog("Emitting call answered event after fulfill channelId=\(channelId) uuid=\(answeredUUID.uuidString) nativeMedia=\(shouldConnectNatively)")
            self?.onCallAnswered(answeredCall)
        }
    }

    func provider(_ provider: CXProvider, perform action: CXEndCallAction) {
        let callId = action.callUUID.uuidString
        callKitLog("CXEndCallAction received uuid=\(callId)")
        // Ending a call that is still pending (never answered here, not an
        // outgoing call) is the user declining the incoming ring — e.g. the
        // lock-screen Decline button. Tell the backend before the state is
        // cleared so the user's other devices stop ringing too.
        if pendingCalls[action.callUUID] != nil, !outgoingCallUUIDs.contains(action.callUUID) {
            reportDecline(uuid: action.callUUID)
        }
        onCallEnded(callId)

        // Keyed off the session as well as activeNativeMediaUUID: if the
        // pointer was cleared by an earlier failure, ending the call must still
        // tear down the room it is running.
        if isNativeMediaCall(action.callUUID) {
            let mediaSession = mediaSessionProvider()
            Task {
                await mediaSession.disconnect()
            }
        }

        action.fulfill()
        callKitLog("Fulfilled CXEndCallAction uuid=\(callId)")
        clearCallState(uuid: action.callUUID)
    }

    func provider(_ provider: CXProvider, perform action: CXSetMutedCallAction) {
        callKitLog("CXSetMutedCallAction received uuid=\(action.callUUID.uuidString) muted=\(action.isMuted)")
        if isNativeMediaCall(action.callUUID) {
            mediaSessionProvider().setAudioMuted(action.isMuted)
        }
        action.fulfill()
        callKitLog("Fulfilled CXSetMutedCallAction uuid=\(action.callUUID.uuidString) muted=\(action.isMuted)")
    }

    func provider(_ provider: CXProvider, didActivate audioSession: AVAudioSession) {
        isCallKitAudioSessionActive = true
        guard hasActiveNativeMedia() else {
            callKitLog("AVAudioSession activated by CallKit; native media not active yet")
            return
        }
        callKitLog("AVAudioSession activated by CallKit for native media")
        mediaSessionProvider().activateAudioEngine(reason: "provider didActivate", audioSession: audioSession)
    }

    func provider(_ provider: CXProvider, didDeactivate audioSession: AVAudioSession) {
        isCallKitAudioSessionActive = false
        guard hasActiveNativeMedia() else {
            callKitLog("AVAudioSession deactivated by CallKit; no native media session active")
            return
        }
        callKitLog("AVAudioSession deactivated by CallKit for native media")
        mediaSessionProvider().deactivateAudioEngine(audioSession: audioSession)
    }

    func provider(_ provider: CXProvider, timedOutPerforming action: CXAction) {
        let callUUID = (action as? CXCallAction)?.callUUID.uuidString ?? "nil"
        callKitLog("CXProvider timed out performing action=\(type(of: action)) uuid=\(callUUID)")
    }

    private func clearCallState(uuid: UUID) {
        callKitLog("Clearing call state uuid=\(uuid.uuidString)")
        stopRingStatePolling(uuid: uuid)
        pendingCalls.removeValue(forKey: uuid)
        pendingCallTokens.removeValue(forKey: uuid)
        pendingRingStatusUrls.removeValue(forKey: uuid)
        if activeCallUUID == uuid { activeCallUUID = nil }
        // Keyed by the answered call itself: JS replays the pending answer on
        // every foreground, so it must go when that call ends for any reason,
        // while clearing an unrelated ring (e.g. a declined second call) must
        // not drop it.
        if pendingAnsweredCall?.callUUID == uuid { pendingAnsweredCall = nil }
        if activeNativeMediaUUID == uuid { activeNativeMediaUUID = nil }
        outgoingCallUUIDs.remove(uuid)
        reportedConnectedOutgoingCallUUIDs.remove(uuid)
        completePendingEndCall(uuid: uuid)
    }

    private func appendPendingEndCallCompletion(uuid: UUID, _ completion: @escaping () -> Void) {
        var completions = pendingEndCallCompletions[uuid] ?? []
        completions.append(completion)
        pendingEndCallCompletions[uuid] = completions
    }

    private func completePendingEndCall(uuid: UUID) {
        guard let completions = pendingEndCallCompletions.removeValue(forKey: uuid) else { return }
        for completion in completions {
            completion()
        }
    }

    private func completeAllPendingEndCalls() {
        let completions = pendingEndCallCompletions.values.flatMap { $0 }
        pendingEndCallCompletions.removeAll()
        for completion in completions {
            completion()
        }
    }

    private func startRingStatePolling(uuid: UUID, ringStatusUrl: String, bearerToken: String) {
        guard let url = URL(string: ringStatusUrl) else {
            callKitLog("Invalid ringStatusUrl in VoIP payload uuid=\(uuid.uuidString)")
            return
        }
        stopRingStatePolling(uuid: uuid)
        let poller = RingStatePoller(uuid: uuid, url: url, bearerToken: bearerToken) { [weak self] uuid, status in
            self?.handleRemoteRingResolution(uuid: uuid, status: status)
        }
        ringPollers[uuid] = poller
        poller.start()
    }

    private func stopRingStatePolling(uuid: UUID) {
        guard let poller = ringPollers.removeValue(forKey: uuid) else { return }
        poller.cancel()
    }

    private func stopAllRingStatePolling() {
        let pollers = Array(ringPollers.values)
        ringPollers.removeAll()
        for poller in pollers {
            poller.cancel()
        }
    }

    /// Report a local decline of a ringing call to the backend (best-effort).
    /// Needs the VoIP payload's ring-status URL and LiveKit token; older
    /// backends without either simply leave other devices ringing as before.
    private func reportDecline(uuid: UUID) {
        guard let ringStatusUrl = pendingRingStatusUrls[uuid],
              let token = pendingCallTokens[uuid]?.token else {
            callKitLog("Skipping decline report; no ring credential uuid=\(uuid.uuidString)")
            return
        }
        RingDeclineReporter.report(uuid: uuid, ringStatusUrl: ringStatusUrl, bearerToken: token)
    }

    private func handleRemoteRingResolution(uuid: UUID, status: RingStatePoller.ResolvedStatus) {
        stopRingStatePolling(uuid: uuid)
        // A late in-flight response can land after the ring resolved locally
        // (answered/declined/displaced) — pendingCalls is already empty then.
        // A ring that arrived during an active call never owns activeCallUUID,
        // so pendingCalls alone decides whether it is still ringing.
        guard pendingCalls[uuid] != nil else {
            callKitLog("Ignoring remote ring resolution; call no longer pending uuid=\(uuid.uuidString)")
            return
        }
        let reason: CXCallEndedReason
        switch status {
        case .answered: reason = .answeredElsewhere
        case .declined: reason = .declinedElsewhere
        case .ended: reason = .remoteEnded
        // Nobody answered within the poller's window: ring no longer.
        case .expired: reason = .unanswered
        }
        callKitLog("Ending ringing call from remote resolution uuid=\(uuid.uuidString) reason=\(reason.rawValue)")
        // reportCall(with:endedAt:reason:) does not trigger the
        // CXEndCallAction delegate, so notify JS and clear state here.
        provider.reportCall(with: uuid, endedAt: nil, reason: reason)
        onCallEnded(uuid.uuidString)
        clearCallState(uuid: uuid)
    }

    private func activateNativeMediaAudioIfNeeded(reason: String) {
        guard hasActiveNativeMedia() else { return }
        guard isCallKitAudioSessionActive else {
            callKitLog("Native media waiting for CallKit AVAudioSession activation reason=\(reason)")
            return
        }
        callKitLog("Applying existing CallKit AVAudioSession activation to native media reason=\(reason) \(describeCurrentAudioRoute())")
        mediaSessionProvider().activateAudioEngine(reason: reason)
    }

    private func canStartNativeMediaConnect(uuid: UUID) -> Bool {
        activeCallUUID == uuid && activeNativeMediaUUID == uuid
    }

    private func makeProviderConfiguration() -> CXProviderConfiguration {
        let config = CXProviderConfiguration()
        config.supportsVideo = true
        config.maximumCallsPerCallGroup = 1
        config.supportedHandleTypes = [.generic]
        return config
    }

    private func applyProviderConfiguration(reason: String) {
        let config = providerConfiguration ?? makeProviderConfiguration()
        providerConfiguration = config
        callKitLog("Applying CXProvider configuration reason=\(reason)")
        provider.configuration = config
    }

    private func describeCurrentAudioRoute() -> String {
        let session = AVAudioSession.sharedInstance()
        let inputs = session.currentRoute.inputs.map { $0.portType.rawValue }.joined(separator: ",")
        let outputs = session.currentRoute.outputs.map { $0.portType.rawValue }.joined(separator: ",")
        return "audioRoute(inputs=[\(inputs)], outputs=[\(outputs)])"
    }

    private func onMain(_ block: @escaping () -> Void) {
        if Thread.isMainThread {
            block()
        } else {
            DispatchQueue.main.async(execute: block)
        }
    }
}
