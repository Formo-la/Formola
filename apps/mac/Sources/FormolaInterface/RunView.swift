import AppKit
import FormolaModel
import FormolaProcess
import SwiftUI

/// Follows one run from start to end: what is happening, what it asks of the person, and
/// how it ended. Every flow with a server is this view over a different run.
struct RunView: View {
    let run: SyncRun
    /// The workspace it is about, as people call it.
    let name: String
    /// The server's name for it, which its operator needs for a code.
    var handle: String?
    /// Where the group is. A typed code names no server, so the invitation page says it.
    var origin: String?
    var person: (String) -> String? = { _ in nil }
    /// Who sits here.
    var me: String?
    /// A device that came since this Mac last sent something.
    var isNew: (String) -> Bool = { _ in false }
    let close: () -> Void
    var again: (() -> Void)?
    /// Going on alone, for an owner whose server can't be asked to end the group.
    var leave: (() -> Void)?

    /// Nobody has to agree that signing in worked. What it was for goes on by itself, or the
    /// page behind this one says who is signed in.
    private var goesOn: Bool { run.purpose == .signIn && run.outcome == .done }

    var body: some View {
        Group {
            if goesOn {
                working
            } else if let ending = SyncWords.ending(of: run, in: name) {
                EndingPage(run: run, ending: ending, close: close, again: again, leave: run.isCutOff ? leave : nil)
            } else if let question = run.question {
                asked(question)
            } else {
                working
            }
        }
        .onChange(of: goesOn, initial: true) {
            guard goesOn else { return }
            announce("Signed in with GitHub")
            close()
        }
    }

    @ViewBuilder private func asked(_ question: SyncRun.Question) -> some View {
        switch question {
        case .saveKey(let saved): SaveKeyPage(run: run, saved: saved, name: name)
        case .findKey: FindKeyPage(run: run)
        case .ticket: TicketPage(run: run, handle: handle)
        case .admission(let grant):
            let own = run.purpose == .device(for: nil)
            let title = grant.label.map { own ? "Add \($0) to \(grant.title)?" : "Give \(grant.name) access to \(grant.title)?" }
            let detail = grant.label.map { device in
                if run.route == .invitation {
                    let check = own ? "Continue only if you just accepted your invitation on \(device)."
                        : "Someone used the private link on \(device). The device name is self-reported. Continue only if you know this was \(grant.name)."
                    return "\(check) That device gets a copy of every issue and can make changes as \(grant.name)."
                }
                let check = own ? "Continue only if you made this request on \(device)."
                    : "Continue only if \(grant.name) sent you the request for \(device) directly."
                return "\(check) That device will get a copy and can change issues as \(grant.name)."
            }
            FlowPage(title: title ?? "Join \(grant.title)?",
                     detail: detail ?? "You’ll join as \(grant.name). Continue only if this link came directly from the owner.") {
                Note(text: run.hosted ? "Formola's server" : grant.origin)
                PreviewNote()
            } actions: {
                DeclineButton(run: run)
                AgreeButton(run: run, title: grant.label == nil ? "Join" : "Grant access", byReturn: false)
            }
        case .words(let words): WordsPage(run: run, words: words, name: name, person: person)
        case .recipients(let members, let unsent):
            RecipientsPage(run: run, members: members, unsent: unsent, name: name, person: person, me: me, isNew: isNew)
        case .recovery(let copy): RecoveryPage(run: run, copy: copy)
        case .account(let account): AccountReviewPage(run: run, account: account)
        case .sessions(let sessions): SessionsPage(run: run, sessions: sessions)
        }
    }

    @ViewBuilder private var working: some View {
        switch run.step {
        case .invited(let invitation, let code, _): InvitedPage(run: run, invitation: invitation, code: code, origin: origin)
        case .code(let url, let code, _): GitHubCodePage(run: run, url: url, code: code)
        default:
            let detail = switch run.route {
            case .invitation: "The owner must approve the device before it can join."
            case .privateReply: "Access requires the owner’s approval. A device request alone grants nothing."
            case .live: SyncWords.nature(run.purpose, name)
            }
            FlowPage(title: title, detail: detail) {
                Working(text: run.stopping ? "Stopping at the next safe point" : SyncWords.step(of: run))
                if let deadline = run.deadline { Countdown(end: deadline) }
            } actions: {
                StopButton(run: run)
            }
        }
    }

    private var title: String {
        switch run.purpose {
        case .turnOn: "Turning on sync for \(name)"
        case .device(for: let who): who.map { "Adding a device for \($0)" } ?? "Adding a device"
        case .person(let who): "Adding \(who)"
        case .remove: "Removing"
        case .recipients: "Sending your edits"
        case .finish: "Finishing an earlier change"
        case .newKey: "Making a new recovery key"
        case .checkKey: "Checking the recovery key"
        case .updateKey: "Updating the recovery key's file"
        case .end: "Turning off sync for \(name)"
        case .join: "Joining"
        case .recover: "Recovering"
        case .signIn: "Signing in"
        case .automatic, .quiet: "Working"
        }
    }
}

private struct StopButton: View {
    let run: SyncRun
    var title = "Stop"
    var body: some View {
        Button(title) { run.stop() }.buttonStyle(Secondary()).keyboardShortcut(.cancelAction).disabled(run.stopping)
    }
}

private struct DeclineButton: View {
    let run: SyncRun
    var title = "Cancel"
    var danger = false
    var body: some View {
        Button(title) { run.decline() }.buttonStyle(Secondary(danger: danger)).keyboardShortcut(.cancelAction)
            .disabled(!run.isAsking)
    }
}

private struct AgreeButton: View {
    let run: SyncRun
    let title: String
    var disabled = false
    /// Off where Return would be too quick an answer.
    var byReturn = true
    var body: some View {
        Button(title) { run.answer(.yes) }.buttonStyle(Primary())
            .keyboardShortcut(byReturn ? .defaultAction : nil)
            .disabled(disabled || !run.isAsking)
    }
}

private extension SyncRun {
    /// Why the last answer didn't do. The question is still open.
    var news: String? { problem.map(SyncWords.failure) }
}

private struct RunProblem: View {
    let run: SyncRun
    var body: some View {
        if let news = run.news { Note(text: news, color: Palette.signal) }
    }
}

// MARK: The recovery key

private struct SaveKeyPage: View {
    let run: SyncRun
    let saved: SyncRun.SavedKey?
    let name: String
    @State private var safe = false
    @Environment(\.look) private var look

    private var title: String {
        switch run.purpose {
        case .newKey, .remove: "Save your new recovery key"
        case .updateKey: "Save the updated file"
        default: "Save your recovery key"
        }
    }

    var body: some View {
        FlowPage(title: title, detail: SyncWords.key(name, hosted: run.hosted), news: run.news) {
            HStack(spacing: Gap.section) {
                Image(systemName: saved == nil ? "key" : "checkmark").font(.system(size: 14, weight: .medium))
                    .foregroundStyle(saved == nil ? Palette.ink2 : Palette.done).frame(width: 20).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(saved?.name ?? "Not saved yet").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink)
                        .lineLimit(1).truncationMode(.middle)
                    Text(saved == nil ? "Formola never shows the key or puts it on the clipboard." : "Saved and verified.")
                        .font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                Button(saved == nil ? "Save as file…" : "Save another…") { save() }.buttonStyle(Secondary()).disabled(!run.isAsking)
            }
            .padding(12).slab(Palette.panel, radius: 11)
            if saved?.portable == true {
                Note(text: "This drive keeps no file permissions. Whoever holds the drive can use the key.", color: Palette.progress)
            }
            RunProblem(run: run)
            Note(text: "Keep this file off this Mac, somewhere private. Anyone with the file and the encrypted copy can read \(name). The copy refreshes about monthly and can miss recent changes. Without the key or a device, you can’t recover this workspace.",
                 color: Palette.ink3)
            Toggle("I saved my recovery key somewhere safe", isOn: $safe).toggleStyle(.checkbox)
                .font(look.ui(TypeSize.control)).foregroundStyle(Palette.ink).disabled(saved == nil)
        } actions: {
            DeclineButton(run: run)
            AgreeButton(run: run, title: "Continue", disabled: saved == nil || !safe)
        }
        .onChange(of: saved) { safe = false }
    }

    private func save() {
        let panel = NSSavePanel()
        panel.title = title
        panel.message = "Choose a place that isn't only on this Mac."
        panel.nameFieldStringValue = "\(name) recovery key.formolakey"
        panel.canCreateDirectories = true
        guard panel.runModal() == .OK, let file = panel.url else { return }
        run.answer(.file(file))
    }
}

private struct FindKeyPage: View {
    let run: SyncRun

    private var detail: String {
        switch run.purpose {
        case .finish: "Choose the file you saved the new key in. It comes into use with this change."
        case .newKey, .remove: "Choose the file you just saved the new key in. Formola reads it back before it starts using it."
        case .recover: "Choose the file you saved when sync was turned on. It opens the encrypted copy on the server."
        default: "Choose the file you saved your recovery key in. Formola compares it on this Mac and sends nothing."
        }
    }

    var body: some View {
        FlowPage(title: "Open your recovery key", detail: detail, news: run.news) {
            RunProblem(run: run)
            if run.purpose == .finish {
                Button("I lost that file. Make another new key") { run.loseKey() }.buttonStyle(Aside()).disabled(!run.isAsking)
            }
        } actions: {
            DeclineButton(run: run)
            Button("Choose file…") { choose() }.buttonStyle(Primary()).keyboardShortcut(.defaultAction).disabled(!run.isAsking)
        }
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.title = "Open your recovery key"
        panel.canChooseDirectories = false
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let file = panel.url else { return }
        run.answer(.file(file))
    }
}

// MARK: Codes from the server and from GitHub

/// A server of one's own admits a workspace with a code its operator makes.
private struct TicketPage: View {
    let run: SyncRun
    let handle: String?
    @State private var code = ""
    @Environment(\.look) private var look

    var body: some View {
        FlowPage(title: "Get a code from the server",
                 detail: "Whoever runs the server makes it with this command. It works once, for 5 minutes. DATABASE is the server's own file.",
                 news: run.news) {
            if let handle = found { CopyBox(label: "Command", text: SyncWords.operatorCommand(run.purpose, handle: handle)) }
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("Code").font(look.ui(TypeSize.label, .medium)).foregroundStyle(Palette.ink2)
                Field(label: "Code from the server", text: $code, mono: true, first: true, submit: send)
            }
            RunProblem(run: run)
        } actions: {
            DeclineButton(run: run)
            Button("Continue") { send() }.buttonStyle(Primary()).keyboardShortcut(.defaultAction)
                .disabled(typed.isEmpty || !run.isAsking)
        }
    }

    private var found: String? {
        if case .kit(let handle, _, _) = run.step { return handle }
        return handle
    }

    private var typed: String { code.trimmingCharacters(in: .whitespacesAndNewlines) }

    private func send() {
        guard !typed.isEmpty else { return }
        run.answer(.text(typed))
        code = ""
    }
}

private struct GitHubCodePage: View {
    let run: SyncRun
    let url: String
    let code: String
    @State private var opened = false
    @Environment(\.look) private var look
    @Environment(\.build) private var build

    /// The page is GitHub's own, or the person is told where the code really goes.
    private var page: URL? {
        guard let link = URL(string: url), link.scheme == "https", link.host() == "github.com", link.user() == nil else { return nil }
        return link
    }

    private var instructions: String {
        guard page != nil else { return "Open \(url) in your browser and type the code there." }
        if build.channel == .staging {
            return "At github.com/login/device, use your invited GitHub account. Approve only Formola Staging."
        }
        return "Formola opens github.com/login/device. Type the code there and approve."
    }

    var body: some View {
        FlowPage(title: "Enter this code on GitHub", detail: instructions) {
            Text(code).font(look.mono(24, .medium)).tracking(3).foregroundStyle(Palette.ink)
                .textSelection(.enabled)
                .frame(maxWidth: .infinity).frame(height: 60)
                .slab(Palette.floor, radius: 10)
                .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(Palette.line2, lineWidth: 1))
                .accessibilityLabel("Code")
                .accessibilityValue(SyncWords.spelled(code))
            if let deadline = run.deadline { Countdown(end: deadline) }
            Working(text: SyncWords.step(of: run))
            Note(text: "Only enter a code you requested. Formola reads your public GitHub profile and keeps your account number. It requests no private repository access and stores no email address.",
                 color: Palette.ink3)
        } actions: {
            StopButton(run: run, title: "Cancel")
            Button(opened ? "Open GitHub again" : "Copy code and open GitHub") {
                Pasteboard.copy(code)
                if let page { NSWorkspace.shared.open(page) }
                opened = true
            }
            .buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
    }
}

private struct AccountReviewPage: View {
    let run: SyncRun
    let account: SyncReview.Account

    var body: some View {
        let login = account.login.map { "@\($0)" }
        FlowPage(title: "Sign in as \(login ?? "this GitHub account")?",
                 detail: "This Mac stays signed in until you sign out, for up to 30 days. Your issues, name and picture here stay as they are.") {
            if !account.revoked {
                Note(text: "GitHub didn't confirm that the permission used for this sign-in has ended. You can remove it in GitHub's settings, under Applications.",
                     color: Palette.progress)
            }
        } actions: {
            DeclineButton(run: run, title: "Not me")
            AgreeButton(run: run, title: "Sign in")
        }
    }
}

/// Every signed-in place is taken, so one gives way.
private struct SessionsPage: View {
    let run: SyncRun
    let sessions: [AccountSession]
    @State private var chosen: String?
    @Environment(\.look) private var look

    var body: some View {
        FlowPage(title: "Sign out somewhere else first",
                 detail: "Your account is signed in on \(sessions.count) devices, which is the limit. Choose the one to sign out. Its issues stay there.",
                 news: run.news) {
            VStack(spacing: Gap.tight) {
                ForEach(sessions) { session in
                    ChoiceRow(title: "Signed in \(SyncWords.when(Date(timeIntervalSince1970: Double(session.issued))))",
                              detail: "Ends by itself \(SyncWords.when(Date(timeIntervalSince1970: Double(session.expires))))",
                              on: chosen == session.id) { chosen = session.id }
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Signed-in devices")
            RunProblem(run: run)
        } actions: {
            DeclineButton(run: run)
            Button("Sign it out") { if let chosen { run.answer(.text(chosen)) } }
                .buttonStyle(Primary()).keyboardShortcut(.defaultAction).disabled(chosen == nil || !run.isAsking)
        }
    }
}

/// One of several choices, as a whole row to click.
struct ChoiceRow: View {
    let title: String
    let detail: String
    let on: Bool
    var enabled = true
    let choose: () -> Void
    @Environment(\.look) private var look

    var body: some View {
        Button(action: choose) {
            HStack(spacing: Gap.panel) {
                Image(systemName: on ? "largecircle.fill.circle" : "circle").font(.system(size: 13))
                    .foregroundStyle(on ? Palette.ink : Palette.ink3).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(look.ui(TypeSize.control, .medium)).foregroundStyle(enabled ? Palette.ink : Palette.ink3)
                    if !detail.isEmpty {
                        Text(detail).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    }
                }
                .multilineTextAlignment(.leading)
                .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 11).padding(.vertical, 9)
            .background(RoundedRectangle(cornerRadius: 9, style: .continuous).fill(on ? Palette.raised : Palette.panel))
            .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(on ? Palette.line3 : Palette.line, lineWidth: 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

// MARK: Pairing

private struct InvitedPage: View {
    let run: SyncRun
    let invitation: String
    let code: String
    let origin: String?
    @Environment(\.look) private var look

    private var someone: String? { if case .person(let who) = run.purpose { who } else { nil } }

    var body: some View {
        FlowPage(title: someone.map { "Invite \($0)" } ?? "Add a device",
                 detail: "\(someone == nil ? "On the other device" : "On their Mac"), open Formola and choose Join a workspace. Paste the invitation there, or show this code to its camera.") {
            HStack(alignment: .center, spacing: 16) {
                QRCode(text: invitation)
                VStack(alignment: .leading, spacing: Gap.panel) {
                    CopyButton(title: "Copy invitation", text: invitation, secret: true)
                    if let deadline = run.deadline { Countdown(end: deadline) }
                    Text("Works once.").font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
                    if someone != nil {
                        Note(text: "Send it in a message only the two of you read.", color: Palette.ink3)
                    }
                }
            }
            VStack(alignment: .leading, spacing: Gap.inset) {
                Text("OR TYPE THIS CODE").font(look.ui(TypeSize.caption, .medium)).tracking(0.6).foregroundStyle(Palette.ink3)
                Text(SyncWords.grouped(code)).font(look.mono(TypeSize.control)).foregroundStyle(Palette.ink)
                    .textSelection(.enabled).lineSpacing(4)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel("Code")
                    .accessibilityValue(SyncWords.spelled(code))
                if let origin {
                    Note(text: "Formola also asks there for the server's address: \(origin)", color: Palette.ink3).textSelection(.enabled)
                }
            }
            Working(text: SyncWords.step(of: run))
        } actions: {
            StopButton(run: run, title: "Cancel invitation")
        }
    }
}

/// Six words that match only when nobody sits between the two devices.
private struct WordsPage: View {
    let run: SyncRun
    let words: SyncReview.Words
    let name: String
    let person: (String) -> String?
    @Environment(\.look) private var look

    private var joining: Bool { run.purpose == .join }
    private var known: String { words.person.flatMap(person) ?? words.name }

    private var detail: String {
        switch run.purpose {
        case .person: "\(words.label) is asking to join \(name) as \(known). Call them and compare their screen with this one."
        case .device(for: nil): "\(words.label) is asking to join \(name) as another device of yours. Compare its screen with this one."
        case .device: "\(words.label) is asking to join \(name) as another device of \(known). Compare its screen with this one."
        default: "Compare them with the screen of whoever invited you, in person or on a call."
            + (Person.isUnnamed(words.name) ? "" : " You join as \(words.name).")
        }
    }

    var body: some View {
        FlowPage(title: "Do both screens show these six words?", detail: detail) {
            Grid(horizontalSpacing: Gap.inset, verticalSpacing: Gap.inset) {
                ForEach(0..<2, id: \.self) { row in
                    GridRow {
                        ForEach(0..<3, id: \.self) { column in word(row * 3 + column) }
                    }
                }
            }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Six words")
            if let deadline = run.deadline { Countdown(end: deadline) }
            Note(text: joining
                 ? "If the words differ, choose They don't match. This Mac is not added and gets no issues."
                 : "Once added, it can read every issue in \(name), with Trash and versions nobody has chosen between. If the words differ, choose They don't match. It is not added and gets no issues.",
                 color: Palette.ink3)
        } actions: {
            DeclineButton(run: run, title: "They don't match", danger: true)
            AgreeButton(run: run, title: "They match", byReturn: false)
        }
    }

    private func word(_ index: Int) -> some View {
        HStack(spacing: 7) {
            Text("\(index + 1)").foregroundStyle(Palette.ink3).font(look.mono(TypeSize.key)).accessibilityHidden(true)
            Text(words.words.indices.contains(index) ? words.words[index] : "").foregroundStyle(Palette.ink)
                .font(look.mono(TypeSize.item)).lineLimit(1).minimumScaleFactor(0.8)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity).frame(height: 32)
        .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.raised))
        .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(Palette.line2, lineWidth: 1))
    }
}

/// Someone joined while this Mac had edits to send. They would get those too.
private struct RecipientsPage: View {
    let run: SyncRun
    let members: [SyncStatus.Member]
    let unsent: Int
    let name: String
    let person: (String) -> String?
    let me: String?
    let isNew: (String) -> Bool
    @Environment(\.look) private var look

    var body: some View {
        FlowPage(title: "Send your edits to these devices?",
                 detail: "Who can read \(name) changed while \(SyncWords.changes(unsent)) waited on this Mac. Everyone here gets \(unsent == 1 ? "it" : "them") once you agree.") {
            VStack(spacing: 0) {
                ForEach(members) { member in
                    DeviceRow(label: member.label, detail: member.person == me ? "You" : person(member.person) ?? "Someone new") {
                        if isNew(member.device) {
                            Text("New").font(look.ui(TypeSize.caption, .medium)).foregroundStyle(Palette.ink)
                                .padding(.horizontal, 7).padding(.vertical, 2)
                                .background(Capsule(style: .circular).fill(Palette.raised))
                                .overlay(Capsule(style: .circular).strokeBorder(Palette.line2, lineWidth: 1))
                        }
                    }
                }
            }
            .slab(Palette.panel, radius: 11)
        } actions: {
            DeclineButton(run: run, title: "Not yet")
            AgreeButton(run: run, title: "Send them", byReturn: false)
        }
    }
}

private struct RecoveryPage: View {
    let run: SyncRun
    let copy: SyncReview.Recovery

    var body: some View {
        FlowPage(title: "Open this copy of \(copy.name)?",
                 detail: "It was finished \(SyncWords.when(Date(timeIntervalSince1970: Double(copy.seconds)))). Anything written after that isn't in it.") {
            if copy.gap {
                Note(text: "Your key's file is older than this copy, and Formola can't prove that nothing happened in between. Compare it with what you remember.",
                     color: Palette.progress)
            }
            Note(text: SyncWords.recovering)
            if run.hosted {
                Note(text: "It keeps one of the two places your account has on Formola's server. Only a device that still has the old workspace can turn it off there.",
                     color: Palette.ink3)
            }
        } actions: {
            DeclineButton(run: run)
            AgreeButton(run: run, title: "Open it")
        }
    }
}

// MARK: The end

private struct EndingPage: View {
    let run: SyncRun
    let ending: SyncWords.Ending
    let close: () -> Void
    let again: (() -> Void)?
    let leave: (() -> Void)?
    @Environment(\.look) private var look

    private var worked: Bool { run.outcome == .done }

    var body: some View {
        FlowPage(title: ending.title, detail: ending.detail, news: ending.detail) {
            if worked { StatusMark(status: .done, size: 22) }
        } actions: {
            if !worked, let again { Button("Start again", action: again).buttonStyle(Secondary()) }
            if let leave { Button("Leave with my own copy…", action: leave).buttonStyle(Secondary()) }
            Button(worked ? "Done" : "Close", action: close).buttonStyle(Primary()).keyboardShortcut(.defaultAction)
        }
    }
}

/// A device in the group, by the name it gave itself.
struct DeviceRow<Trailing: View>: View {
    let label: String?
    let detail: String
    @ViewBuilder let trailing: () -> Trailing
    @Environment(\.look) private var look

    var body: some View {
        HStack(spacing: 11) {
            Image(systemName: "laptopcomputer").font(.system(size: 14)).foregroundStyle(Palette.ink2).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(label ?? "A device without a name").font(look.ui(TypeSize.control, .medium)).foregroundStyle(Palette.ink).lineLimit(1)
                Text(detail).font(look.ui(TypeSize.metadata)).foregroundStyle(Palette.ink3)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            trailing()
        }
        .padding(.horizontal, 12).padding(.vertical, 9)
    }
}
