import SwiftUI
import UIKit
import WebKit

struct ContentView: View {
    private let defaultLiveRawURL = "https://raw.githubusercontent.com/hanhk112023-jpg/cloud-pixel-phone/live/url.txt"
    private let savedListKey = "ugcloud_saved_servers_v2"

    @AppStorage("ug_keep_awake") private var keepAwake: Bool = true
    @AppStorage("ug_edge_fill") private var edgeToEdgeFill: Bool = true
    @AppStorage("ug_auto_connect") private var autoConnectOnLaunch: Bool = false

    @State private var selectedTab: Int = 0
    @State private var liveURL: String = ""
    @State private var livePingMs: Int? = nil
    @State private var liveModel: String = "Redmi K30 Pro"
    @State private var liveAndroidVer: String = "Android 11"
    @State private var liveResolution: String = "540×1200"
    @State private var liveIPText: String = "Đang kiểm tra IP..."
    @State private var livePreviewImage: UIImage? = nil
    @State private var inputURL: String = ""
    @State private var showAddSheet: Bool = false
    @State private var activeURL: URL? = nil
    @State private var savedServers: [String] = []
    @State private var fetchingLive: Bool = false
    @State private var statusMessage: String? = nil
    @State private var reloadTrigger: Int = 0
    @State private var webLoading: Bool = false
    @State private var showEdgeTray: Bool = false
    @State private var trayAutoHideWork: DispatchWorkItem? = nil

    // Obsidian Carbon + Electric Cyan / Emerald OLED Palette
    private let bgRoot = Color(red: 7/255, green: 10/255, blue: 16/255)
    private let cardSurface = Color(red: 14/255, green: 19/255, blue: 29/255)
    private let cardElevated = Color(red: 21/255, green: 29/255, blue: 43/255)
    private let strokeSoft = Color.white.opacity(0.08)
    private let accentCyan = Color(red: 14/255, green: 165/255, blue: 233/255)
    private let accentSky = Color(red: 56/255, green: 189/255, blue: 248/255)
    private let accentEmerald = Color(red: 16/255, green: 185/255, blue: 129/255)

    var body: some View {
        ZStack {
            bgRoot.ignoresSafeArea()

            if let url = activeURL {
                playerView(url: url)
            } else {
                mainShellView
            }
        }
        .preferredColorScheme(.dark)
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = keepAwake
            loadSavedServers()
            refreshGitHubLive(autoOpen: autoConnectOnLaunch)
        }
        .onChange(of: keepAwake) { val in
            UIApplication.shared.isIdleTimerDisabled = val
        }
        .sheet(isPresented: $showAddSheet) {
            addServerSheet
        }
    }

    // =========================================================================
    // SHELL CHÍNH 2 TAB TINH GỌN (MÁY CLOUD · CÀI ĐẶT)
    // =========================================================================
    private var mainShellView: some View {
        VStack(spacing: 0) {
            if selectedTab == 0 {
                devicesTabView
            } else {
                settingsTabView
            }

            HStack(spacing: 0) {
                tabButton(index: 0, title: "Máy Cloud", icon: "iphone.gen3")
                tabButton(index: 1, title: "Cài Đặt", icon: "slider.horizontal.3")
            }
            .padding(.top, 8)
            .padding(.bottom, 4)
            .background(cardSurface.ignoresSafeArea(edges: .bottom))
            .overlay(Rectangle().frame(height: 0.5).foregroundColor(strokeSoft), alignment: .top)
        }
    }

    private func tabButton(index: Int, title: String, icon: String) -> some View {
        let active = selectedTab == index
        return Button(action: {
            haptic(.light)
            selectedTab = index
        }) {
            VStack(spacing: 4) {
                Image(systemName: icon)
                    .font(.system(size: 20, weight: active ? .semibold : .regular))
                Text(title)
                    .font(.system(size: 12, weight: active ? .semibold : .medium))
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 2)
            .foregroundColor(active ? accentSky : Color.white.opacity(0.5))
        }
    }

    // =========================================================================
    // TAB 1: DANH SÁCH MÁY CLOUD + LIVE PREVIEW LỚN SẮC NÉT
    // =========================================================================
    private var devicesTabView: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 18) {
                // Top Bar rõ ràng, to dễ bấm
                HStack(spacing: 12) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(LinearGradient(
                                colors: [accentCyan, Color(red: 3/255, green: 105/255, blue: 161/255)],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            ))
                            .frame(width: 42, height: 42)
                        Image(systemName: "bolt.fill")
                            .font(.system(size: 19, weight: .bold))
                            .foregroundColor(.white)
                    }

                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 7) {
                            Text("UGCloud")
                                .font(.system(size: 22, weight: .bold))
                                .foregroundColor(.white)
                            Text("ARM64")
                                .font(.system(size: 10, weight: .heavy, design: .monospaced))
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2.5)
                                .background(accentCyan.opacity(0.22))
                                .foregroundColor(accentSky)
                                .cornerRadius(5)
                        }
                        Text("Redroid ARM64 Native · 60 FPS")
                            .font(.system(size: 12.5))
                            .foregroundColor(.white.opacity(0.55))
                    }

                    Spacer()

                    Button(action: {
                        haptic(.light)
                        refreshGitHubLive(autoOpen: false)
                    }) {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 16, weight: .semibold))
                            .foregroundColor(.white.opacity(0.9))
                            .frame(width: 38, height: 38)
                            .background(cardElevated)
                            .clipShape(Circle())
                            .overlay(Circle().stroke(strokeSoft, lineWidth: 1))
                    }

                    Button(action: {
                        haptic(.light)
                        showAddSheet = true
                    }) {
                        Image(systemName: "plus")
                            .font(.system(size: 17, weight: .bold))
                            .foregroundColor(.white)
                            .frame(width: 38, height: 38)
                            .background(accentCyan)
                            .clipShape(Circle())
                    }
                }
                .padding(.top, 6)

                // HERO LIVE DEVICE CARD LỚN (CÓ ẢNH CHỤP MÀN HÌNH THẬT)
                VStack(spacing: 16) {
                    HStack(alignment: .top, spacing: 14) {
                        // Khung xem trước màn hình thật lớn rõ
                        ZStack {
                            RoundedRectangle(cornerRadius: 14, style: .continuous)
                                .fill(Color.black)
                                .frame(width: 112, height: 228)

                            if let img = livePreviewImage {
                                Image(uiImage: img)
                                    .resizable()
                                    .scaledToFill()
                                    .frame(width: 112, height: 228)
                                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
                            } else {
                                VStack(spacing: 8) {
                                    Image(systemName: "iphone.gen3")
                                        .font(.system(size: 28))
                                        .foregroundColor(accentSky.opacity(0.8))
                                    Text(liveAndroidVer)
                                        .font(.system(size: 11, weight: .bold))
                                        .foregroundColor(.white.opacity(0.75))
                                }
                            }
                        }
                        .overlay(
                            RoundedRectangle(cornerRadius: 14, style: .continuous)
                                .stroke(Color.white.opacity(0.16), lineWidth: 1.2)
                        )

                        // Thông số live real-time to rõ
                        VStack(alignment: .leading, spacing: 9) {
                            HStack(spacing: 6) {
                                Circle()
                                    .fill(liveURL.isEmpty ? Color.orange : accentEmerald)
                                    .frame(width: 8, height: 8)
                                Text(liveURL.isEmpty ? "NGOẠI TUYẾN" : "ONLINE 24/7")
                                    .font(.system(size: 11.5, weight: .bold, design: .monospaced))
                                    .foregroundColor(liveURL.isEmpty ? Color.orange : accentEmerald)

                                Spacer()

                                if let ms = livePingMs {
                                    Text("\(ms)ms")
                                        .font(.system(size: 11, weight: .bold, design: .monospaced))
                                        .padding(.horizontal, 7)
                                        .padding(.vertical, 3)
                                        .background((ms < 120 ? accentEmerald : Color.orange).opacity(0.18))
                                        .foregroundColor(ms < 120 ? accentEmerald : Color.orange)
                                        .cornerRadius(6)
                                }
                            }

                            Text(liveModel)
                                .font(.system(size: 19, weight: .bold))
                                .foregroundColor(.white)
                                .lineLimit(1)

                            HStack(spacing: 6) {
                                miniPill(liveAndroidVer, tint: accentSky)
                                miniPill("ARM64", tint: accentEmerald)
                            }

                            miniPill(liveResolution, tint: .white.opacity(0.82))

                            // IP thực tế của máy Android
                            HStack(spacing: 6) {
                                Image(systemName: "network")
                                    .font(.system(size: 12))
                                    .foregroundColor(accentSky)
                                Text(liveIPText)
                                    .font(.system(size: 12, weight: .semibold, design: .monospaced))
                                    .foregroundColor(.white.opacity(0.85))
                                    .lineLimit(2)
                            }
                            .padding(.top, 2)

                            Text(liveURL.isEmpty ? "Chưa tìm thấy link live" : liveURL.replacingOccurrences(of: "https://", with: ""))
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundColor(.white.opacity(0.42))
                                .lineLimit(1)
                                .truncationMode(.middle)
                        }
                    }

                    // Nút vào máy full-width to, dễ bấm
                    Button(action: {
                        haptic(.medium)
                        if !liveURL.isEmpty {
                            openServer(liveURL)
                        } else {
                            refreshGitHubLive(autoOpen: true)
                        }
                    }) {
                        HStack(spacing: 8) {
                            if fetchingLive {
                                ProgressView().progressViewStyle(CircularProgressViewStyle(tint: .white)).scaleEffect(0.85)
                            } else {
                                Image(systemName: "play.fill")
                                    .font(.system(size: 14))
                            }
                            Text("Mở Điện Thoại Cloud")
                                .font(.system(size: 16, weight: .bold))
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 14)
                        .background(LinearGradient(
                            colors: [accentCyan, Color(red: 2/255, green: 132/255, blue: 199/255)],
                            startPoint: .leading,
                            endPoint: .trailing
                        ))
                        .foregroundColor(.white)
                        .cornerRadius(13)
                    }

                    if let msg = statusMessage {
                        Text(msg)
                            .font(.system(size: 12.5))
                            .foregroundColor(Color(red: 248/255, green: 113/255, blue: 113/255))
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .padding(16)
                .background(cardSurface)
                .cornerRadius(18)
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(strokeSoft, lineWidth: 1))

                // MÁY CHỦ VPS / LINK ĐÃ LƯU
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("MÁY CHỦ ĐÃ LƯU")
                            .font(.system(size: 10.5, weight: .bold))
                            .foregroundColor(.white.opacity(0.45))
                        Spacer()
                        Button("+ Thêm VPS / Link") {
                            haptic(.light)
                            showAddSheet = true
                        }
                        .font(.system(size: 11.5, weight: .semibold))
                        .foregroundColor(accentSky)
                    }

                    if savedServers.isEmpty {
                        Text("Chạm \"+ Thêm VPS / Link\" để kết nối máy chủ Debian Việt Nam / Singapore riêng (http://ip:8080).")
                            .font(.system(size: 12))
                            .foregroundColor(.white.opacity(0.45))
                            .padding(12)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(cardSurface)
                            .cornerRadius(12)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(strokeSoft, lineWidth: 1))
                    } else {
                        ForEach(savedServers, id: \.self) { srv in
                            HStack(spacing: 8) {
                                Button(action: {
                                    haptic(.medium)
                                    openServer(srv)
                                }) {
                                    HStack(spacing: 8) {
                                        Circle()
                                            .fill(accentEmerald)
                                            .frame(width: 7, height: 7)
                                        Text(srv.replacingOccurrences(of: "https://", with: ""))
                                            .font(.system(size: 12, design: .monospaced))
                                            .foregroundColor(.white.opacity(0.9))
                                            .lineLimit(1)
                                            .truncationMode(.middle)
                                        Spacer()
                                        Image(systemName: "chevron.right")
                                            .font(.system(size: 11, weight: .semibold))
                                            .foregroundColor(accentSky)
                                    }
                                }
                                Button(action: { removeSaved(srv) }) {
                                    Image(systemName: "trash")
                                        .font(.system(size: 11.5))
                                        .foregroundColor(.red.opacity(0.75))
                                        .padding(6)
                                }
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 10)
                            .background(cardSurface)
                            .cornerRadius(11)
                            .overlay(RoundedRectangle(cornerRadius: 11).stroke(strokeSoft, lineWidth: 1))
                        }
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 16)
        }
    }

    // =========================================================================
    // TAB 2: CÀI ĐẶT NHỎ GỌN
    // =========================================================================
    private var settingsTabView: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 14) {
                Text("Cài Đặt")
                    .font(.system(size: 20, weight: .bold))
                    .foregroundColor(.white)
                    .padding(.top, 6)

                VStack(spacing: 0) {
                    settingToggle(
                        title: "Tràn viền 100% iPhone",
                        subtitle: "Lấp đầy toàn màn hình, bỏ khung đen thừa",
                        isOn: $edgeToEdgeFill,
                        tint: accentCyan
                    )
                    Divider().background(strokeSoft)
                    settingToggle(
                        title: "Giữ sáng màn hình (AFK)",
                        subtitle: "Chống khóa màn hình khi treo máy",
                        isOn: $keepAwake,
                        tint: accentEmerald
                    )
                    Divider().background(strokeSoft)
                    settingToggle(
                        title: "Tự vào máy khi mở App",
                        subtitle: "Bỏ qua trang chủ, kết nối thẳng vào Android",
                        isOn: $autoConnectOnLaunch,
                        tint: accentSky
                    )
                }
                .background(cardSurface)
                .cornerRadius(14)
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(strokeSoft, lineWidth: 1))

                Button(action: clearWebCache) {
                    HStack {
                        Image(systemName: "sparkles")
                            .foregroundColor(accentSky)
                        Text("Xóa bộ nhớ đệm WebView")
                            .font(.system(size: 13.5, weight: .semibold))
                        Spacer()
                    }
                    .padding(13)
                    .background(cardSurface)
                    .foregroundColor(.white)
                    .cornerRadius(13)
                    .overlay(RoundedRectangle(cornerRadius: 13).stroke(strokeSoft, lineWidth: 1))
                }

                VStack(alignment: .leading, spacing: 4) {
                    Text("PHIÊN BẢN")
                        .font(.system(size: 10, weight: .bold))
                        .foregroundColor(.white.opacity(0.45))
                    Text("UGCloud iOS v3.0 · Redroid AOSP ARM64 · Rust Binary WS · Auto IP VN")
                        .font(.system(size: 11.5))
                        .foregroundColor(.white.opacity(0.72))
                }
                .padding(13)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(cardSurface)
                .cornerRadius(13)
                .overlay(RoundedRectangle(cornerRadius: 13).stroke(strokeSoft, lineWidth: 1))
            }
            .padding(.horizontal, 14)
        }
    }

    private func settingToggle(title: String, subtitle: String, isOn: Binding<Bool>, tint: Color) -> some View {
        Toggle(isOn: isOn) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 13.5, weight: .semibold))
                    .foregroundColor(.white)
                Text(subtitle)
                    .font(.system(size: 11))
                    .foregroundColor(.white.opacity(0.48))
            }
        }
        .tint(tint)
        .padding(.horizontal, 13)
        .padding(.vertical, 11)
    }

    // =========================================================================
    // SHEET THÊM MÁY CHỦ
    // =========================================================================
    private var addServerSheet: some View {
        NavigationView {
            ZStack {
                bgRoot.ignoresSafeArea()
                VStack(alignment: .leading, spacing: 12) {
                    Text("Nhập link Cloudflare Tunnel hoặc IP VPS (http://ip:8080):")
                        .font(.system(size: 12))
                        .foregroundColor(.white.opacity(0.6))

                    TextField("https://xxxx.trycloudflare.com", text: $inputURL)
                        .keyboardType(.URL)
                        .autocapitalization(.none)
                        .disableAutocorrection(true)
                        .padding(11)
                        .background(cardSurface)
                        .foregroundColor(.white)
                        .cornerRadius(10)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.white.opacity(0.14), lineWidth: 1))

                    Button(action: {
                        showAddSheet = false
                        connectManualURL()
                    }) {
                        Text("Lưu & Mở Máy")
                            .font(.system(size: 14, weight: .bold))
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 12)
                            .background(accentCyan)
                            .foregroundColor(.white)
                            .cornerRadius(10)
                    }
                    Spacer()
                }
                .padding(16)
            }
            .navigationTitle("Thêm Máy Chủ")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Đóng") { showAddSheet = false }
                }
            }
        }
    }

    // =========================================================================
    // TRÌNH ĐIỀU KHIỂN TOÀN MÀN HÌNH 100% + EDGE HANDLE SIÊU MẢNH (GAME TURBO)
    // Không còn nút tròn góc trên-trái che thanh trạng thái Android!
    // =========================================================================
    private func playerView(url: URL) -> some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                CloudWebView(
                    url: url,
                    edgeToEdgeFit: edgeToEdgeFill,
                    reloadTrigger: $reloadTrigger,
                    isLoading: $webLoading
                )
                .frame(width: geo.size.width, height: geo.size.height)
                .ignoresSafeArea(.all)

                if webLoading {
                    VStack(spacing: 10) {
                        ProgressView()
                            .progressViewStyle(CircularProgressViewStyle(tint: accentSky))
                            .scaleEffect(1.15)
                        Text("Đang kết nối...")
                            .font(.system(size: 13.5, weight: .semibold))
                            .foregroundColor(.white.opacity(0.92))
                    }
                    .padding(.horizontal, 20)
                    .padding(.vertical, 14)
                    .background(Color.black.opacity(0.78))
                    .cornerRadius(14)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }

                // Khay nút siêu mảnh ở mép trái (36% chiều cao) — không bao giờ đè lên thanh trạng thái hay bottom sheet!
                HStack(spacing: 6) {
                    // Thanh nắm siêu mảnh 4.5pt x 42pt
                    Button(action: toggleEdgeTray) {
                        Capsule()
                            .fill(Color.white.opacity(showEdgeTray ? 0.9 : 0.38))
                            .frame(width: 4.5, height: 42)
                            .padding(.vertical, 10)
                            .padding(.horizontal, 6)
                            .contentShape(Rectangle())
                    }

                    if showEdgeTray {
                        HStack(spacing: 8) {
                            trayIconButton(icon: "arrow.clockwise", tint: .white) {
                                reloadTrigger += 1
                                hideEdgeTray()
                            }
                            trayIconButton(
                                icon: edgeToEdgeFill ? "rectangle.arrowtriangle.2.inward" : "rectangle.arrowtriangle.2.outward",
                                tint: accentSky
                            ) {
                                edgeToEdgeFill.toggle()
                                reloadTrigger += 1
                                hideEdgeTray()
                            }
                            trayIconButton(icon: "xmark", tint: Color(red: 248/255, green: 113/255, blue: 113/255)) {
                                hideEdgeTray()
                                activeURL = nil
                                refreshGitHubLive(autoOpen: false)
                            }
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 6)
                        .background(Color(red: 10/255, green: 15/255, blue: 24/255).opacity(0.88))
                        .clipShape(Capsule())
                        .overlay(Capsule().stroke(Color.white.opacity(0.16), lineWidth: 1))
                        .transition(.move(edge: .leading).combined(with: .opacity))
                    }
                }
                .position(x: showEdgeTray ? 88 : 11, y: geo.size.height * 0.36)
            }
            .frame(width: geo.size.width, height: geo.size.height)
            .background(Color.black)
        }
        .ignoresSafeArea(.all)
        .edgesIgnoringSafeArea(.all)
        .statusBar(hidden: true)
    }

    private func trayIconButton(icon: String, tint: Color, action: @escaping () -> Void) -> some View {
        Button(action: {
            haptic(.light)
            action()
        }) {
            Image(systemName: icon)
                .font(.system(size: 14, weight: .bold))
                .foregroundColor(tint)
                .frame(width: 32, height: 32)
                .background(Color.white.opacity(0.09))
                .clipShape(Circle())
        }
    }

    private func toggleEdgeTray() {
        haptic(.light)
        trayAutoHideWork?.cancel()
        withAnimation(.spring(response: 0.24, dampingFraction: 0.82)) {
            showEdgeTray.toggle()
        }
        if showEdgeTray {
            let work = DispatchWorkItem { hideEdgeTray() }
            trayAutoHideWork = work
            DispatchQueue.main.asyncAfter(deadline: .now() + 4.0, execute: work)
        }
    }

    private func hideEdgeTray() {
        trayAutoHideWork?.cancel()
        withAnimation(.easeOut(duration: 0.18)) {
            showEdgeTray = false
        }
    }

    private func miniPill(_ text: String, tint: Color) -> some View {
        Text(text)
            .font(.system(size: 11, weight: .bold, design: .monospaced))
            .padding(.horizontal, 8)
            .padding(.vertical, 3.5)
            .background(tint.opacity(0.15))
            .foregroundColor(tint)
            .cornerRadius(6)
    }

    // =========================================================================
    // NETWORK & LIVE METADATA FETCHING
    // =========================================================================
    private func refreshGitHubLive(autoOpen: Bool) {
        guard let reqURL = URL(string: defaultLiveRawURL + "?t=\(Int(Date().timeIntervalSince1970))") else { return }
        fetchingLive = true
        statusMessage = nil

        URLSession.shared.dataTask(with: reqURL) { data, _, err in
            DispatchQueue.main.async {
                fetchingLive = false
                if let err = err {
                    if autoOpen { statusMessage = "Lỗi kết nối: \(err.localizedDescription)" }
                    return
                }
                guard let data = data,
                      let raw = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
                      raw.hasPrefix("http") else {
                    if autoOpen { statusMessage = "Chưa có máy Cloud Phone nào đang bật." }
                    return
                }
                liveURL = raw
                fetchLiveTelemetry(for: raw)
                if autoOpen {
                    openServer(raw)
                }
            }
        }.resume()
    }

    private func fetchLiveTelemetry(for base: String) {
        let trimmed = base.hasSuffix("/") ? String(base.dropLast()) : base

        // 1. Đo Ping
        if let pingURL = URL(string: "\(trimmed)/api/ping") {
            let start = Date()
            var req = URLRequest(url: pingURL, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 5)
            req.httpMethod = "GET"
            URLSession.shared.dataTask(with: req) { _, resp, _ in
                if let http = resp as? HTTPURLResponse, http.statusCode == 200 {
                    let ms = max(1, Int(Date().timeIntervalSince(start) * 1000))
                    DispatchQueue.main.async { livePingMs = ms }
                }
            }.resume()
        }

        // 2. Lấy thông số thiết bị thật (/api/status)
        if let statusURL = URL(string: "\(trimmed)/api/status") {
            URLSession.shared.dataTask(with: statusURL) { data, _, _ in
                guard let data = data,
                      let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let dev = json["device"] as? [String: Any] else { return }
                let model = (dev["model"] as? String ?? "Redmi K30 Pro").replacingOccurrences(of: "_", with: " ")
                let ver = dev["android_version"] as? String ?? "11"
                let res = (dev["resolution"] as? String ?? "540x1200").replacingOccurrences(of: "x", with: "×")
                DispatchQueue.main.async {
                    liveModel = model
                    liveAndroidVer = "Android \(ver)"
                    liveResolution = res
                }
            }.resume()
        }

        // 3. Lấy IP thực tế (/api/ip)
        if let ipURL = URL(string: "\(trimmed)/api/ip") {
            URLSession.shared.dataTask(with: ipURL) { data, _, _ in
                guard let data = data,
                      let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                      let ip = json["ip"] as? String else { return }
                let cc = (json["country"] as? String ?? "").uppercased()
                let flag = cc == "VN" ? "🇻🇳" : (cc == "SG" ? "🇸🇬" : "🌐")
                DispatchQueue.main.async {
                    liveIPText = "\(flag) \(ip) (\(cc.isEmpty ? "Net" : cc))"
                }
            }.resume()
        }

        // 4. Lấy ảnh chụp màn hình thật trực tiếp làm thumbnail
        if let shotURL = URL(string: "\(trimmed)/api/screenshot?format=png&t=\(Int(Date().timeIntervalSince1970))") {
            URLSession.shared.dataTask(with: shotURL) { data, _, _ in
                if let data = data, let img = UIImage(data: data) {
                    DispatchQueue.main.async {
                        livePreviewImage = img
                    }
                }
            }.resume()
        }
    }

    private func connectManualURL() {
        var clean = inputURL.trimmingCharacters(in: .whitespacesAndNewlines)
        if clean.isEmpty { return }
        if !clean.hasPrefix("http://") && !clean.hasPrefix("https://") {
            clean = "https://" + clean
        }
        openServer(clean)
    }

    private func openServer(_ raw: String) {
        guard let url = URL(string: raw) else {
            statusMessage = "Đường dẫn URL không hợp lệ."
            return
        }
        statusMessage = nil
        saveServer(raw)
        activeURL = url
    }

    private func loadSavedServers() {
        savedServers = UserDefaults.standard.stringArray(forKey: savedListKey) ?? []
    }

    private func saveServer(_ raw: String) {
        var list = savedServers.filter { $0 != raw }
        list.insert(raw, at: 0)
        if list.count > 8 { list = Array(list.prefix(8)) }
        savedServers = list
        UserDefaults.standard.set(list, forKey: savedListKey)
    }

    private func removeSaved(_ raw: String) {
        savedServers.removeAll { $0 == raw }
        UserDefaults.standard.set(savedServers, forKey: savedListKey)
    }

    private func clearWebCache() {
        haptic(.medium)
        let types = WKWebsiteDataStore.allWebsiteDataTypes()
        WKWebsiteDataStore.default().removeData(ofTypes: types, modifiedSince: .distantPast) {}
    }

    private func haptic(_ style: UIImpactFeedbackGenerator.FeedbackStyle) {
        UIImpactFeedbackGenerator(style: style).impactOccurred()
    }
}
