import AVFoundation
import CoreImage
import FormolaModel
import SwiftUI

/// Reads the code of an invitation from another screen with this Mac's camera. Pictures
/// stay in memory only until they were looked at.
struct ScanPage: View {
    let found: @MainActor (String) -> Void
    let cancel: () -> Void
    @State private var camera = Camera()

    /// macOS ends an app that asks for the camera without saying why in its bundle.
    static var isOffered: Bool { Bundle.main.object(forInfoDictionaryKey: "NSCameraUsageDescription") != nil }

    var body: some View {
        FlowPage(title: "Show the code to this Mac's camera",
                 detail: "Hold the screen with the code in front of it. Formola looks only for the code and keeps no pictures.") {
            switch camera.state {
            case .starting: Working(text: "Starting the camera")
            case .watching(let session):
                CameraPreview(session: session)
                    .frame(height: 250)
                    .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .accessibilityElement()
                    .accessibilityLabel("What the camera sees")
            case .refused:
                Note(text: "Formola may not use the camera. Allow it in System Settings, under Privacy & Security, or paste the invitation instead.",
                     color: Palette.progress)
            case .missing: Note(text: "This Mac has no camera to use. Paste the invitation instead.", color: Palette.progress)
            }
        } actions: {
            Button("Cancel", action: cancel).buttonStyle(Secondary()).keyboardShortcut(.cancelAction)
        }
        .task { await camera.start(found) }
        .onDisappear { camera.stop() }
    }
}

@MainActor @Observable
private final class Camera {
    enum State { case starting, watching(AVCaptureSession), refused, missing }
    private(set) var state = State.starting
    @ObservationIgnored private var watcher: Watcher?

    func start(_ found: @escaping @MainActor (String) -> Void) async {
        guard await AVCaptureDevice.requestAccess(for: .video) else { return state = .refused }
        guard !Task.isCancelled else { return }
        let watcher = Watcher { text in Task { @MainActor in found(text) } }
        guard await watcher.start() else { return state = .missing }
        guard !Task.isCancelled else { return watcher.stop() }
        self.watcher = watcher
        state = .watching(watcher.session)
    }

    func stop() { watcher?.stop() }
}

/// The camera and everything it sees stay on this queue.
private final class Watcher: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "la.formo.scanner")
    private let found: @Sendable (String) -> Void
    private let reader = CodeReader()
    private var over = false

    init(_ found: @escaping @Sendable (String) -> Void) { self.found = found }

    /// False without a camera.
    func start() async -> Bool {
        await withCheckedContinuation { done in
            queue.async { [self] in
                let output = AVCaptureVideoDataOutput()
                guard let device = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: device),
                      session.canAddInput(input), session.canAddOutput(output) else { return done.resume(returning: false) }
                session.addInput(input)
                session.addOutput(output)
                output.setSampleBufferDelegate(self, queue: queue)
                session.startRunning()
                done.resume(returning: true)
            }
        }
    }

    func stop() {
        queue.async { [self] in
            over = true
            session.stopRunning()
        }
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput buffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard !over, let frame = CMSampleBufferGetImageBuffer(buffer),
              let text = reader.text(in: CIImage(cvPixelBuffer: frame)) else { return }
        over = true
        found(text)
    }
}

private struct CameraPreview: NSViewRepresentable {
    let session: AVCaptureSession

    func makeNSView(context: Context) -> NSView {
        let view = NSView()
        let layer = AVCaptureVideoPreviewLayer(session: session)
        layer.videoGravity = .resizeAspectFill
        view.layer = layer
        view.wantsLayer = true
        return view
    }

    func updateNSView(_ view: NSView, context: Context) {}
}

/// Finds the text of a code in a picture.
struct CodeReader {
    private let detector = CIDetector(ofType: CIDetectorTypeQRCode, context: nil,
                                      options: [CIDetectorAccuracy: CIDetectorAccuracyHigh])

    func text(in picture: CIImage) -> String? {
        detector?.features(in: picture).lazy.compactMap { ($0 as? CIQRCodeFeature)?.messageString }.first
    }
}
