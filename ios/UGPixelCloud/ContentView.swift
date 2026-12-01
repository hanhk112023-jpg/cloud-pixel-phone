import SwiftUI
import UIKit
import WebKit

struct ContentView: View {
    private let defaultLiveRawURL = "https://raw.githubusercontent.com/hanhk112023-jpg/cloud-pixel-phone/live/url.txt"
    private let savedListKey = "ugpixel_saved_servers_v1"

    @AppStorage("ug_keep_awake") private var keepAwake: Bool = true
    @AppStorage("ug_edge_fill") private var edgeToEdgeFill: Bool = true

    @State private var selectedTab: Int = 0
    @State private var liveURL: String = ""
    @State private var livePingMs: Int? = nil
    @State private var inputURL: String = ""
    @State private var showAddSheet: Bool = false
    @State private var activeURL: URL? = nil
    @State private var savedServers: [String] = []
    @State private var fetchingLive: Bool = false
    @State private var statusMessage: String? = nil
    @State private var reloadTrigger: Int = 0
    @State private var webLoading: Bool = false
    @State private var showExitTray: Bool = false

    private let bgDark = Color(red: 10/255, green: 14/255, blue: 22/255)
    private let cardBg = Color(red: 17/255, green: 23/255, blue: 34/255)
    private let elevatedBg = Color(red: 23/255, green: 32/255, blue: 48/255)
    private let accentCyan = Color(red: 14/255, green: 165/255, blue: 233/255)
    private let accentEmerald = Color(red: 16/255, green: 185/255, blue: 129/255)

    var body: some View {
        ZStack {
            bgDark.ignoresSafeArea()

            if let url = activeURL {
                playerView(url: url)
            } else {
                mainShellView
            }
        }
        .onAppear {
            UIApplication.shared.isIdleTimerDisabled = keepAwake
            loadSavedServers()
            refreshGitHubLive(autoOpen: false)
        }
        .onChange(of: keepAwake) { val in
            UIApplication.shared.isIdleTimerDisabled = val
        }
        .sheet(isPresented: $showAddSheet) {
            addServerSheet
        }
    }

    // =========================================================================
    // GIAO DIỆN CHÍNH KIỂU UGPHONE iOS (2 TAB: MÁY CLOUD & CÀI ĐẶT)
    // =========================================================================
    private var mainShellView: some View {
        VStack(spacing: 0) {
            if selectedTab == 0 {
                devicesTabView
            } else {
                settingsTabView
            }

            // Bottom Tab Bar tinh gọn kiểu UGPhone iOS
            HStack(spacing: 0) {
                tabButton(index: 0, title: "Máy Cloud", icon: "iphone.gen3")
                tabButton(index: 1, title: "Cài Đặt", icon: "slider.horizontal.3")
            }
            .padding(.top, 10)
            .padding(.bottom, 6)
            .background(cardBg.ignoresSafeArea(edges: .bottom))
            .overlay(Rectangle().frame(height: 1).foregroundColor(Color.white.opacity(0.08)), alignment: .top)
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
                    .font(.system(size: 19, weight: active ? .bold : .medium))
                Text(title)
                    .font(.caption2.weight(active ? .bold : .medium))
            }
            .frame(maxWidth: .infinity)
            .foregroundColor(active ? accentCyan : Color.gray)
        }
    }

    // =========================================================================
    // TAB 1: DANH SÁCH MÁY CLOUD (UGPHONE CARD)
    // =========================================================================
    private var devicesTabView: some View {
        ScrollView(showsIndicators: false) {
            VStack(alignment: .leading, spacing: 18) {
                // Header
                HStack {
                    HStack(spacing: 10) {
                        ZStack {
                            RoundedRectangle(cornerRadius: 12)
                                .fill(LinearGradient(
                                    colors: [accentCyan, Color(red: 2/255, green: 132/255, blue: 199/255)],
                                    startPoint: .topLeading,
                                    endPoint: .bottomTrailing
                                ))
                                .frame(width: 40, height: 40)
                            Image(systemName: "iphone.gen3")
                                .font(.system(size: 18, weight: .bold))
                                .foregroundColor(.white)
                        }
                        VStack(alignment: .leading, spacing: 1) {
                            Text("UGPixel Cloud")
                                .font(.headline.bold())
                                .foregroundColor(.white)
                            Text("Debian 12 · Rust 60FPS · VN Low-Latency")
                                .font(.caption2)
                                .foregroundColor(accentCyan)
                        }
                    }

                    Spacer()

                    Button(action: {
                        haptic(.light)
                        showAddSheet = true
                    }) {
                        Image(systemName: "plus")
                            .font(.system(size: 15, weight: .bold))
                            .foregroundColor(.white)
                            .frame(width: 34, height: 34)
                            .background(elevatedBg)
                            .clipShape(Circle())
                            .overlay(Circle().stroke(Color.white.opacity(0.12), lineWidth: 1))
                    }
                }
                .padding(.top, 8)

                // HERO CLOUD PHONE CARD (KIỂU UGPHONE iOS)
                VStack(spacing: 14) {
                    HStack(alignment: .top, spacing: 14) {
                        // Khung xem trước điện thoại mini
                        ZStack {
                            RoundedRectangle(cornerRadius: 14)
                                .fill(LinearGradient(
                                    colors: [Color(red: 15/255, green: 28/255, blue: 48/255),
                                             Color(red: 8/255, green: 13/255, blue: 24/255)],
                                    startPoint: .top,
                                    endPoint: .bottom
                                ))
                                .frame(width: 78, height: 148)
                                .overlay(
                                    RoundedRectangle(cornerRadius: 14)
                                        .stroke(Color.white.opacity(0.16), lineWidth: 1.5)
                                )

                            VStack(spacing: 8) {
                                Capsule()
                                    .fill(Color.black)
                                    .frame(width: 24, height: 5)
                                    .padding(.top, 6)
                                Spacer()
                                Image(systemName: "bolt.shield.fill")
                                    .font(.system(size: 24))
                                    .foregroundColor(accentCyan)
                                Text("Android 14")
                                    .font(.system(size: 9, weight: .bold))
                                    .foregroundColor(.white.opacity(0.85))
                                Spacer()
                                Capsule()
                                    .fill(Color.white.opacity(0.35))
                                    .frame(width: 26, height: 3)
                                    .padding(.bottom, 6)
                            }
                            .frame(width: 78, height: 148)
                        }

                        // Thông số máy
                        VStack(alignment: .leading, spacing: 8) {
                            HStack(spacing: 6) {
                                Circle()
                                    .fill(liveURL.isEmpty ? Color.orange : accentEmerald)
                                    .frame(width: 8, height: 8)
                                Text(liveURL.isEmpty ? "CHƯA CÓ PHIÊN LIVE" : "TRỰC TUYẾN 24/7")
                                    .font(.system(size: 10, weight: .bold))
                                    .foregroundColor(liveURL.isEmpty ? Color.orange : accentEmerald)
                            }

                            Text("Redmi K30 Pro · Android 10")
                                .font(.title3.bold())
                                .foregroundColor(.white)

                            HStack(spacing: 6) {
                                specChip("H.264 60FPS")
                                specChip("KVM")
                                if let ms = livePingMs {
                                    specChip("\(ms)ms", tint: ms < 80 ? accentEmerald : Color.orange)
                                }
                            }

                            Text(liveURL.isEmpty ? "Chưa tìm thấy link từ nhánh live." : liveURL)
                                .font(.system(size: 10.5, design: .monospaced))
                                .foregroundColor(.gray)
                                .lineLimit(2)
                                .truncationMode(.middle)

                            Spacer(minLength: 0)

                            HStack(spacing: 8) {
                                Button(action: {
                                    haptic(.light)
                                    refreshGitHubLive(autoOpen: false)
                                }) {
                                    HStack(spacing: 4) {
                                        if fetchingLive {
                                            ProgressView().scaleEffect(0.75)
                                        } else {
                                            Image(systemName: "arrow.clockwise")
                                        }
                                        Text("Cập nhật")
                                    }
                                    .font(.caption.bold())
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .background(elevatedBg)
                                    .foregroundColor(.white)
                                    .cornerRadius(8)
                                }
                            }
                        }
                        Spacer(minLength: 0)
                    }

                    // Nút hành động chính: VÀO MÁY NGAY
                    Button(action: {
                        haptic(.medium)
                        if !liveURL.isEmpty {
                            openServer(liveURL)
                        } else {
                            refreshGitHubLive(autoOpen: true)
                        }
                    }) {
                        HStack(spacing: 8) {
                            Image(systemName: "play.fill")
                            Text("Vào Điện Thoại Cloud Ngay")
                                .fontWeight(.bold)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 14)
                        .background(LinearGradient(
                            colors: [accentCyan, Color(red: 2/255, green: 132/255, blue: 199/255)],
                            startPoint: .leading,
                            endPoint: .trailing
                        ))
                        .foregroundColor(.white)
                        .cornerRadius(12)
                    }

                    if let msg = statusMessage {
                        Text(msg)
                            .font(.caption)
                            .foregroundColor(Color(red: 248/255, green: 113/255, blue: 113/255))
                            .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
                .padding(16)
                .background(cardBg)
                .cornerRadius(18)
                .overlay(RoundedRectangle(cornerRadius: 18).stroke(Color.white.opacity(0.09), lineWidth: 1))

                // MÁY CHỦ VPS / LINK ĐÃ LƯU
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("MÁY CHỦ VPS VN / ĐÃ LƯU")
                            .font(.caption.bold())
                            .foregroundColor(.gray)
                        Spacer()
                        Button("Thêm mới") {
                            haptic(.light)
                            showAddSheet = true
                        }
                        .font(.caption.bold())
                        .foregroundColor(accentCyan)
                    }

                    if savedServers.isEmpty {
                        Text("Bấm \"Thêm mới\" để nhập IP VPS Debian Việt Nam (http://ip:8080) hoặc link Cloudflare Tunnel riêng.")
                            .font(.footnote)
                            .foregroundColor(.gray)
                            .padding(14)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(cardBg)
                            .cornerRadius(12)
                    } else {
                        ForEach(savedServers, id: \.self) { srv in
                            HStack(spacing: 10) {
                                Button(action: {
                                    haptic(.medium)
                                    openServer(srv)
                                }) {
                                    HStack(spacing: 10) {
                                        Circle()
                                            .fill(accentEmerald)
                                            .frame(width: 8, height: 8)
                                        Text(srv)
                                            .font(.footnote.monospaced())
                                            .foregroundColor(.white)
                                            .lineLimit(1)
                                            .truncationMode(.middle)
                                        Spacer()
                                        Text("Mở")
                                            .font(.caption.bold())
                                            .padding(.horizontal, 10)
                                            .padding(.vertical, 5)
                                            .background(accentCyan.opacity(0.18))
                                            .foregroundColor(accentCyan)
                                            .cornerRadius(8)
                                    }
                                }
                                Button(action: { removeSaved(srv) }) {
                                    Image(systemName: "trash")
                                        .font(.caption)
                                        .foregroundColor(.red.opacity(0.8))
                                        .padding(6)
                                }
                            }
                            .padding(12)
                            .background(cardBg)
                            .cornerRadius(12)
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color.white.opacity(0.07), lineWidth: 1))
                        }
                    }
                }
            }
            .padding(16)
        }
    }

    // =========================================================================
    // TAB 2: CÀI ĐẶT HIỂN THỊ & TỐI ƯU iOS
    // =========================================================================
    private var settingsTabView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("Cài Đặt Điều Khiển")
                    .font(.title2.bold())
                    .foregroundColor(.white)
                    .padding(.top, 8)

                VStack(spacing: 0) {
                    Toggle(isOn: $edgeToEdgeFill) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Tràn viền vừa khít iPhone")
                                .font(.subheadline.bold())
                                .foregroundColor(.white)
                            Text("Lấp đầy 100% màn hình iPhone không có viền đen")
                                .font(.caption)
                                .foregroundColor(.gray)
                        }
                    }
                    .tint(accentCyan)
                    .padding(14)

                    Divider().background(Color.white.opacity(0.08))

                    Toggle(isOn: $keepAwake) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Giữ màn hình luôn sáng (AFK)")
                                .font(.subheadline.bold())
                                .foregroundColor(.white)
                            Text("Chống tự khóa màn hình khi đang điều khiển game")
                                .font(.caption)
                                .foregroundColor(.gray)
                        }
                    }
                    .tint(accentEmerald)
                    .padding(14)
                }
                .background(cardBg)
                .cornerRadius(14)
                .overlay(RoundedRectangle(cornerRadius: 14).stroke(Color.white.opacity(0.08), lineWidth: 1))

                Button(action: clearWebCache) {
                    HStack {
                        Image(systemName: "sparkles")
                        Text("Xóa bộ nhớ đệm WebView")
                            .fontWeight(.semibold)
                        Spacer()
                    }
                    .padding(14)
                    .background(cardBg)
                    .foregroundColor(.white)
                    .cornerRadius(14)
                    .overlay(RoundedRectangle(cornerRadius: 14).stroke(Color.white.opacity(0.08), lineWidth: 1))
                }

                VStack(alignment: .leading, spacing: 6) {
                    Text("Thông Tin Động Cơ")
                        .font(.caption.bold())
                        .foregroundColor(.gray)
                    Text("UGPixel Cloud iOS v2.0 · Rust Binary WebSocket · TCP_NODELAY · Cloudflare QUIC · Auto Backup")
                        .font(.footnote)
                        .foregroundColor(.white.opacity(0.8))
                }
                .padding(14)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(cardBg)
                .cornerRadius(14)
            }
            .padding(16)
        }
    }

    // =========================================================================
    // SHEET THÊM MÁY CHỦ VPS / TUNNEL
    // =========================================================================
    private var addServerSheet: some View {
        NavigationView {
            ZStack {
                bgDark.ignoresSafeArea()
                VStack(alignment: .leading, spacing: 14) {
                    Text("Nhập link Cloudflare Tunnel hoặc IP VPS Debian Việt Nam:")
                        .font(.footnote)
                        .foregroundColor(.gray)

                    TextField("https://xxxx.trycloudflare.com hoặc http://ip:8080", text: $inputURL)
                        .keyboardType(.URL)
                        .autocapitalization(.none)
                        .disableAutocorrection(true)
                        .padding(12)
                        .background(cardBg)
                        .foregroundColor(.white)
                        .cornerRadius(10)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.white.opacity(0.15), lineWidth: 1))

                    Button(action: {
                        showAddSheet = false
                        connectManualURL()
                    }) {
                        Text("Lưu & Kết Nối Ngay")
                            .fontWeight(.bold)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 13)
                            .background(accentCyan)
                            .foregroundColor(.white)
                            .cornerRadius(11)
                    }
                    Spacer()
                }
                .padding(18)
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
    // TRÌNH ĐIỀU KHIỂN TOÀN MÀN HÌNH 100% PHÙ HỢP KÍCH THƯỚC IPHONE
    // =========================================================================
    private func playerView(url: URL) -> some View {
        ZStack(alignment: .topLeading) {
            CloudWebView(
                url: url,
                edgeToEdgeFit: edgeToEdgeFill,
                reloadTrigger: $reloadTrigger,
                isLoading: $webLoading
            )
            .ignoresSafeArea()

            if webLoading {
                VStack(spacing: 10) {
                    ProgressView()
                        .progressViewStyle(CircularProgressViewStyle(tint: accentCyan))
                        .scaleEffect(1.2)
                    Text("Đang kết nối luồng siêu tốc Rust...")
                        .font(.caption.bold())
                        .foregroundColor(.white)
                }
                .padding(18)
                .background(Color.black.opacity(0.8))
                .cornerRadius(14)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }

            // Nút kéo siêu gọn góc trên trái (không che game, trượt ra để Đổi máy / Tải lại)
            HStack(spacing: 6) {
                Button(action: {
                    haptic(.light)
                    withAnimation(.spring(response: 0.25, dampingFraction: 0.8)) {
                        showExitTray.toggle()
                    }
                }) {
                    Image(systemName: showExitTray ? "chevron.left" : "chevron.right")
                        .font(.system(size: 11, weight: .bold))
                        .foregroundColor(.white.opacity(0.9))
                        .frame(width: 24, height: 28)
                        .background(Color.black.opacity(showExitTray ? 0.78 : 0.42))
                        .clipShape(Capsule())
                        .overlay(Capsule().stroke(Color.white.opacity(0.18), lineWidth: 1))
                }

                if showExitTray {
                    Button(action: {
                        haptic(.light)
                        reloadTrigger += 1
                        withAnimation { showExitTray = false }
                    }) {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 12, weight: .bold))
                            .foregroundColor(.white)
                            .frame(width: 30, height: 28)
                            .background(Color.black.opacity(0.78))
                            .clipShape(Capsule())
                    }

                    Button(action: {
                        haptic(.medium)
                        showExitTray = false
                        activeURL = nil
                    }) {
                        Text("Thoát")
                            .font(.caption2.bold())
                            .foregroundColor(.white)
                            .padding(.horizontal, 10)
                            .frame(height: 28)
                            .background(Color.red.opacity(0.82))
                            .clipShape(Capsule())
                    }
                }
            }
            .padding(.top, 8)
            .padding(.leading, 8)
        }
        .statusBar(hidden: true)
    }

    private func specChip(_ text: String, tint: Color? = nil) -> some View {
        Text(text)
            .font(.system(size: 10, weight: .bold, design: .monospaced))
            .padding(.horizontal, 7)
            .padding(.vertical, 3)
            .background((tint ?? accentCyan).opacity(0.16))
            .foregroundColor(tint ?? accentCyan)
            .cornerRadius(6)
    }

    // =========================================================================
    // NETWORK & HELPERS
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
                measurePing(for: raw)
                if autoOpen {
                    openServer(raw)
                }
            }
        }.resume()
    }

    private func measurePing(for base: String) {
        let trimmed = base.hasSuffix("/") ? String(base.dropLast()) : base
        guard let pingURL = URL(string: "\(trimmed)/api/ping") else { return }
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
