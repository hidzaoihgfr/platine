import AVFoundation
import SwiftUI

/// La première fois : retrouver la musique du PC.
struct Welcome: View {
    @State private var connecting = false
    @State private var typing = false

    var body: some View {
        GeometryReader { g in
            VStack(alignment: .leading, spacing: 0) {
                Spacer(minLength: 20)
                Desk().frame(height: min(260, g.size.height * 0.34)).frame(maxWidth: .infinity)
                Spacer(minLength: 24)
                Text("Retrouve la musique de ton PC").font(.system(.largeTitle, weight: .semibold)).tracking(-0.9).fixedSize(horizontal: false, vertical: true).accessibilityAddTraits(.isHeader)
                Text("Sur le PC, ouvre Platine puis Réglages, et touche « Afficher le QR code ».").font(.body).foregroundStyle(Color.soft).padding(.top, 14)
                Text("L’iPhone et le PC doivent être sur le même Wi-Fi.").font(.body).foregroundStyle(Color.soft).padding(.top, 12)
                Spacer(minLength: 28)
                Wide(title: "Scanner le QR code", icon: "qrcode.viewfinder", pearl: true) { connecting = true }
                Button("Entrer un code à la main") { typing = true }.font(.callout.weight(.medium)).frame(maxWidth: .infinity, minHeight: 50).padding(.top, 6)
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 10)
        }
        .background { Silk() }
        .sheet(isPresented: $connecting) { Connect().foregroundStyle(.white) }
        .sheet(isPresented: $typing) { Connect(byHand: true).foregroundStyle(.white) }
    }
}

/// Un PC et un iPhone, qui jouent la même musique.
struct Desk: View {
    private let bars: [CGFloat] = [0.2, 0.44, 0.3, 0.76, 0.5, 0.94, 0.42, 0.66, 0.24]
    var body: some View {
        GeometryReader { g in
            let h = g.size.height, w = h * 1.34
            ZStack(alignment: .topLeading) {
                RoundedRectangle(cornerRadius: h * 0.02).fill(.white.opacity(0.05)).overlay(RoundedRectangle(cornerRadius: h * 0.02).strokeBorder(.white.opacity(0.16), lineWidth: 1)).frame(width: h * 0.22, height: h * 0.16).offset(x: w * 0.3, y: h * 0.7)
                Color.clear.frame(width: h * 0.52, height: h * 0.055).glassCapsule().offset(x: w * 0.185, y: h * 0.845)
                HStack(alignment: .center, spacing: h * 0.052) {
                    ForEach(bars.indices, id: \.self) { Capsule().fill(LinearGradient.pearl).frame(width: h * 0.02, height: h * 0.44 * bars[$0]) }
                }
                .frame(width: h * 1.02, height: h * 0.7).glass(h * 0.09)
                Color.clear.frame(width: h * 0.43, height: h * 0.84).background(RoundedRectangle(cornerRadius: h * 0.1, style: .continuous).fill(Color.night.opacity(0.9))).glass(h * 0.1)
                    .overlay { Circle().fill(LinearGradient.pearl).frame(width: h * 0.22).overlay(Image(systemName: "play.fill").font(.system(size: h * 0.085)).foregroundStyle(Color.ink).offset(x: h * 0.008)).shadow(color: .white.opacity(0.25), radius: 16) }
                    .offset(x: h * 0.89, y: h * 0.13)
            }
            .frame(width: w, height: h, alignment: .topLeading)
            .frame(maxWidth: .infinity)
        }
        .accessibilityHidden(true)
    }
}

/// Se relier : viser le QR code, ou taper le code.
struct Connect: View {
    var byHand = false
    @State private var invitation: Invitation?
    @State private var code: String?
    @State private var hint: String?
    @State private var refused = false
    @State private var typing: Bool?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        if let code { Pairing(invitation: invitation, code: code) { self.code = nil } } else if typing ?? byHand { TypeCode { code = $0 } } else { camera }
    }

    private var camera: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if refused || Scanner.camera == nil {
                VStack(spacing: 20) {
                    Empty(icon: "camera", title: refused ? "Pas d’accès à l’appareil photo" : "Pas d’appareil photo", text: refused ? "Autorise-le dans Réglages, ou tape le code affiché sous le QR code." : "Tape plutôt le code affiché sous le QR code.")
                    VStack(spacing: 10) {
                        if refused { Wide(title: "Ouvrir Réglages", icon: "gear") { URL(string: UIApplication.openSettingsURLString).map { UIApplication.shared.open($0) } } }
                        Wide(title: "Entrer un code à la main", pearl: true) { typing = true }
                    }
                    .padding(.horizontal, 24)
                    Spacer()
                }
            } else {
                Scanner(refused: $refused) { text in
                    guard code == nil else { return }
                    if let i = URL(string: text).flatMap(Invitation.init) {
                        Touch.done()
                        invitation = i
                        code = i.code
                    } else { hint = "Ce n’est pas le code de Platine." }
                }
                .ignoresSafeArea()
                RoundedRectangle(cornerRadius: 36, style: .continuous).strokeBorder(.white.opacity(0.85), lineWidth: 3).frame(width: 250, height: 250).shadow(color: .black.opacity(0.5), radius: 12)
                VStack {
                    Spacer()
                    Text(hint ?? "Vise le QR code affiché sur ton PC").font(.callout.weight(.medium)).padding(.horizontal, 18).padding(.vertical, 13).glassCapsule(floating: true)
                    Button("Entrer un code à la main") { typing = true }.font(.callout.weight(.medium)).frame(minHeight: 50).padding(.bottom, 20)
                }
            }
        }
        .overlay(alignment: .topTrailing) { Round(icon: "xmark", label: "Fermer") { dismiss() }.padding(18) }
    }
}

private struct TypeCode: View {
    let done: (String) -> Void
    @State private var text = ""
    @FocusState private var focused: Bool
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let code = Invitation.code(text)
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Le code de ton PC").font(.title2.weight(.semibold)).tracking(-0.5).accessibilityAddTraits(.isHeader)
                Spacer()
                Round(icon: "xmark", label: "Fermer", size: 38) { dismiss() }
            }
            Text("Il est écrit sous le QR code, dans les Réglages de Platine. Les tirets ne comptent pas.").font(.callout).foregroundStyle(Color.soft)
            TextField("", text: $text, prompt: Text("K7QX-M2PD-9RTV-4WYZ").foregroundColor(Color.faint))
                .font(.system(.title3, design: .monospaced).weight(.medium)).focused($focused)
                .textInputAutocapitalization(.characters).autocorrectionDisabled().keyboardType(.asciiCapable).submitLabel(.go)
                .onSubmit { code.map(done) }
                .padding(.horizontal, 16).frame(height: 56).glass(18)
                .accessibilityLabel("Code")
            Wide(title: "Se relier", pearl: true) { code.map(done) }.disabled(code == nil).opacity(code == nil ? 0.45 : 1)
            Spacer()
        }
        .padding(22)
        .background { Silk() }
        .onAppear { focused = true }
    }
}

/// Le temps de trouver le PC et de faire connaissance.
struct Pairing: View {
    let invitation: Invitation?
    let code: String
    var back: (() -> Void)?
    @State private var trouble: Trouble?
    @State private var slow = false
    @State private var turn = 0
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 16) {
            Spacer()
            Desk().frame(height: 190)
            if let trouble {
                Text("Pas encore").font(.title.weight(.semibold)).tracking(-0.6).padding(.top, 20)
                Text(trouble.localizedDescription).font(.body).foregroundStyle(Color.soft).multilineTextAlignment(.center)
                Spacer()
                if trouble == .forbidden { Wide(title: "Ouvrir Réglages", icon: "gear", pearl: true) { URL(string: UIApplication.openSettingsURLString).map { UIApplication.shared.open($0) } } }
                Wide(title: "Réessayer", icon: "arrow.clockwise", pearl: trouble != .forbidden) {
                    // Un code refusé ne sert plus : il en faut un autre.
                    if case .said = trouble, let back { return back() }
                    self.trouble = nil
                    turn += 1
                }
                Button("Annuler") { dismiss() }.font(.callout.weight(.medium)).frame(minHeight: 46)
            } else {
                Text("Je cherche \(invitation?.name ?? "ton PC")…").font(.title2.weight(.semibold)).tracking(-0.5).multilineTextAlignment(.center).padding(.top, 20)
                Text(slow ? "Si l’iPhone te demande l’accès au réseau local, accepte. Sur le PC, autorise aussi Platine si Windows le demande." : "Un instant.").font(.body).foregroundStyle(Color.soft).multilineTextAlignment(.center)
                ProgressView().controlSize(.large).padding(.top, 10)
                Spacer()
            }
        }
        .padding(24)
        .frame(maxWidth: .infinity)
        .background { Silk() }
        .interactiveDismissDisabled(trouble == nil)
        .task(id: turn) {
            slow = false
            let hint = Task {
                try? await Task.sleep(nanoseconds: 2_500_000_000)
                if !Task.isCancelled { slow = true }
            }
            defer { hint.cancel() }
            do {
                try await Everything.shared.pair(code: code, with: invitation)
                Touch.done()
                dismiss()
            } catch is CancellationError {} catch { trouble = error as? Trouble ?? .away }
        }
    }
}

// MARK: L'appareil photo

private struct Scanner: UIViewControllerRepresentable {
    static let camera = AVCaptureDevice.default(for: .video)
    @Binding var refused: Bool
    let found: (String) -> Void

    func makeUIViewController(context: Context) -> Eye {
        let e = Eye()
        e.found = found
        AVCaptureDevice.requestAccess(for: .video) { ok in
            Task { @MainActor in if ok { e.look() } else { refused = true } }
        }
        return e
    }
    func updateUIViewController(_ e: Eye, context: Context) { e.found = found }

    final class Eye: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
        var found: (String) -> Void = { _ in }
        private let session = AVCaptureSession()
        private lazy var preview = AVCaptureVideoPreviewLayer(session: session)
        private let queue = DispatchQueue(label: "appareil photo")

        func look() {
            guard session.inputs.isEmpty, let camera = Scanner.camera, let input = try? AVCaptureDeviceInput(device: camera), session.canAddInput(input) else { return }
            session.addInput(input)
            let output = AVCaptureMetadataOutput()
            guard session.canAddOutput(output) else { return }
            session.addOutput(output)
            output.setMetadataObjectsDelegate(self, queue: .main)
            output.metadataObjectTypes = [.qr]
            preview.videoGravity = .resizeAspectFill
            preview.frame = view.bounds
            view.layer.addSublayer(preview)
            queue.async { [session] in session.startRunning() }
        }
        override func viewDidLayoutSubviews() {
            super.viewDidLayoutSubviews()
            preview.frame = view.bounds
        }
        override func viewWillDisappear(_ animated: Bool) {
            super.viewWillDisappear(animated)
            queue.async { [session] in session.stopRunning() }
        }
        func metadataOutput(_ o: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from c: AVCaptureConnection) {
            if let s = (objects.first as? AVMetadataMachineReadableCodeObject)?.stringValue { found(s) }
        }
    }
}
