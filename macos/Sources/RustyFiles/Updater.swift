import AppKit

extension Notification.Name {
    static let rfUpdateChanged = Notification.Name("rustyfiles.updateChanged")
}

extension AppSettings {
    /// Settings › About › Download updates by themselves (on by default, as on Windows).
    static var autoUpdate: Bool {
        get { UserDefaults.standard.object(forKey: "autoUpdate") as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: "autoUpdate"); NotificationCenter.default.post(name: .rfUpdateChanged, object: nil) }
    }

    /// Settings › About › Check for a new version at start: for a copy that does not update itself. Off by default, as on Windows.
    static var checkAtStart: Bool {
        get { UserDefaults.standard.bool(forKey: "checkAtStart") }
        set { UserDefaults.standard.set(newValue, forKey: "checkAtStart") }
    }

    /// Settings › About › Update channel; nil until the user chooses one.
    static var updateChannel: UpdateChannel? {
        get {
            switch UserDefaults.standard.string(forKey: "updateChannel") {
            case "release": return .release
            case "beta": return .beta
            default: return nil
            }
        }
        set {
            UserDefaults.standard.set(newValue.map { $0 == .beta ? "beta" : "release" }, forKey: "updateChannel")
        }
    }
}

/// Updates (rf-app's installer.rs, through rf-mac's Velopack): a look soon after start, then
/// every two hours while "Download updates by themselves" is on; a downloaded version waits for
/// "Restart to update" (Settings › About, the status bar, the app menu), or the next start.
/// A copy Velopack did not pack (this repository's releases) asks GitHub instead, when the user
/// does or once at start if that is on, and offers the new release's page.
@MainActor
enum Updater {
    private(set) static var state: UpdateState?
    private(set) static var checking = false
    private static var timer: Timer?
    /// Counts the checks: an answer that comes after the channel was changed is not shown.
    private static var round = 0

    /// Whether this copy updates itself (packed by Velopack).
    static let installsItself = installedVersion() != nil

    /// The version running (Velopack's, else the bundle's).
    static var version: String {
        installedVersion() ?? (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? coreVersion())
    }

    /// The new version waiting for a restart, if there is one.
    static var ready: String? {
        if case .ready(let v) = state { return v }
        return nil
    }

    /// Whether beta versions are offered (the switch "betaUpdates" is from before the channels).
    static var takesBetas: Bool {
        channelTakesBetas(channel: AppSettings.updateChannel, oldSwitch: UserDefaults.standard.bool(forKey: "betaUpdates"), version: version)
    }

    /// Another channel: what the last check found belongs to the old one.
    static func choose(_ channel: UpdateChannel) {
        AppSettings.updateChannel = channel
        round += 1
        checking = false
        state = nil
        changed()
    }

    /// What the status bar offers, if anything: the restart, or the new release.
    static var notice: String? {
        switch state {
        case .ready(let v): return String(localized: "Restart to update to \(v)")
        case .available(let v, _): return String(localized: "New version available: \(v)")
        default: return nil
        }
    }

    /// What the notice does when it is clicked.
    static func act() {
        if case .available(_, let page) = state, let url = URL(string: page) { NSWorkspace.shared.open(url) } else { restart() }
    }

    static func start() {
        // test copies (snapshots, the self-test) never look
        let env = ProcessInfo.processInfo.environment
        guard env["RF_SNAPSHOT"] == nil, env["RF_SELFTEST"] == nil, env["RF_NOFERRY"] == nil else { return }
        DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
            guard installsItself else {
                if AppSettings.checkAtStart { check(manual: false) }
                return
            }
            if AppSettings.autoUpdate { check(manual: false) }
            // a file manager stays open for days; one call every two hours is well within GitHub's limit
            timer = Timer.scheduledTimer(withTimeInterval: 2 * 3600, repeats: true) { _ in
                MainActor.assumeIsolated { if AppSettings.autoUpdate { check(manual: false) } }
            }
        }
    }

    /// Looks (and downloads), off the main thread. A check asked for by hand says what it found.
    static func check(manual: Bool) {
        guard !checking else { return }
        checking = true
        round += 1
        changed()
        let (mine, betas, current) = (round, takesBetas, version)
        Task.detached(priority: .utility) {
            let own = updateCheck(betas: betas)
            let found: UpdateState
            if case .notInstalled = own { found = await askGitHub(betas: betas, current: current) } else { found = own }
            await MainActor.run {
                guard mine == round else { return }
                state = found
                checking = false
                changed()
                if manual { tell(found) }
            }
        }
    }

    /// Asks GitHub for the releases; rf-mac reads the answer.
    nonisolated private static func askGitHub(betas: Bool, current: String) async -> UpdateState {
        guard let url = URL(string: releaseCheckAddress(betas: betas)) else { return .failed(message: "GitHub") }
        // a connection that stalls must not leave "Looking for updates…" for ever; no cookies or cache are kept
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForResource = 10
        let session = URLSession(configuration: config)
        defer { session.finishTasksAndInvalidate() }
        var request = URLRequest(url: url)
        request.setValue("rusty-explorer/\(current)", forHTTPHeaderField: "User-Agent")
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        do {
            let (body, response) = try await session.data(for: request)
            let status = UInt16(clamping: (response as? HTTPURLResponse)?.statusCode ?? 0)
            return releaseCheckAnswer(status: status, body: body, current: current, betas: betas)
        } catch {
            return .failed(message: error.localizedDescription)
        }
    }

    /// Quits, and Velopack puts the new version in place and starts it.
    static func restart() {
        guard ready != nil else { return }
        AppDelegate.shared.saveSession()
        if updateApplyAndRestart() {
            NSApp.terminate(nil)
        } else {
            state = .failed(message: String(localized: "The update could not be applied."))
            changed()
        }
    }

    private static func changed() {
        NotificationCenter.default.post(name: .rfUpdateChanged, object: nil)
        NotificationCenter.default.post(name: .rfSettingsChanged, object: nil, userInfo: ["key": "updateState"])
    }

    /// The state in a line (Settings › About).
    static var summary: String {
        if checking { return String(localized: "Looking for updates…") }
        switch state {
        case .none: return String(localized: "Version \(version)")
        case .notInstalled: return String(localized: "This copy was not installed from a release, so it does not update itself.")
        case .upToDate: return String(localized: "rustyfiles \(version) is the newest version.")
        case .available(let v, _): return String(localized: "New version available: \(v)")
        case .ready(let v): return String(localized: "rustyfiles \(v) is downloaded and installs when rustyfiles restarts.")
        case .failed(let m): return String(localized: "The update check failed: \(m)")
        }
    }

    private static func tell(_ s: UpdateState) {
        let a = NSAlert()
        a.messageText = summary
        if case .ready = s {
            a.addButton(withTitle: String(localized: "Restart to update"))
            a.addButton(withTitle: String(localized: "Later"))
            if a.runModal() == .alertFirstButtonReturn { restart() }
        } else if case .available = s {
            a.addButton(withTitle: String(localized: "Open"))
            a.addButton(withTitle: String(localized: "Later"))
            if a.runModal() == .alertFirstButtonReturn { act() }
        } else {
            a.runModal()
        }
    }
}
