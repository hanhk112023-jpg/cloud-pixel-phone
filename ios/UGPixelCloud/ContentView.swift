import SwiftUI

struct ContentView: View {
    private let defaultLiveRawURL = "https://raw.githubusercontent.com/hanhk112023-jpg/cloud-pixel-phone/live/url.txt"
    private let savedListKey = "ugpixel_saved_servers_v1"

    @State private var inputURL: String = ""
    @State private var activeURL: URL? = nil
    @State private var savedServers: [String] = []
    @State private var fetchingLive = false
    @State private var errorMsg: String? = nil
    @State private var reloadTrigger = 0
    @State private var webLoading = false
    @State private var showFloatingBar = false

    var body: some View {
        ZStack {
            Color(red: 10/255, green: 14/255, blue: 22/255)
                .ignoresSafeArea()

            if let url = activeURL {
                playerView(url: url)
            } else {
                hubView
            }
        }
        .onAppear {
            loadSavedServers()
        }
    }

    // =========================================================================
    // MÀN HÌNH CHÍNH: KẾT NỐI CLOUD PHONE KIỂU UGPHONE iOS
    // =========================================================================
    private var hubView: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                HStack(spacing: 12) {
                    ZStack {
                        RoundedRectangle(cornerRadius: 14)
                            .fill(LinearGradient(
                                colors: [Color(red: 14/255, green: 165/255, blue: 233/255),
                                         Color(red: 2/255, green: 132/255, blue: 199/255)],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            ))
                            .frame(width: 48, height: 48)
                        Image(systemName: "iphone.gen3")
                            .font(.system(size: 22, weight: .bold))
                            .foregroundColor(.white)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text("UGPixel Cloud")
                            .font(.title2.bold())
                            .foregroundColor(.white)
                        Text("Rust Ultra-Low-Latency · Debian 12 · VN")
                            .font(.caption)
                            .foregroundColor(Color(red: 56/255, green: 189/255, blue: 248/255))
                    }
                    Spacer()
                }
                .padding(.top, 12)

                // Nút tự động lấy link Cloudflare Tunnel mới nhất từ nhánh `live` trên GitHub
                VStack(alignment: .leading, spacing: 10) {
                    Text("KẾT NỐI NHANH 1 CHẠM")
                        .font(.caption.bold())
                        .foregroundColor(.gray)

                    Button(action: fetchLatestGitHubLiveURL) {
                        HStack {
                            if fetchingLive {
                                ProgressView()
                                    .progressViewStyle(CircularProgressViewStyle(tint: .black))
                            } else {
                                Image(systemName: "bolt.fill")
                            }
                            Text(fetchingLive ? "Đang tìm link Cloud Phone đang chạy..." : "Mở Cloud Phone Mới Nhất (GitHub Live)")
                                .fontWeight(.bold)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 14)
                        .background(Color(red: 14/255, green: 165/255, blue: 233/255))
                        .foregroundColor(Color(red: 4/255, green: 19/255, blue: 29/255))
                        .cornerRadius(12)
                    }
                    .disabled(fetchingLive)

                    if let err = errorMsg {
                        Text(err)
                            .font(.caption)
                            .foregroundColor(Color(red: 248/255, green: 113/255, blue: 113/255))
                    }
                }
                .padding(16)
                .background(Color(red: 17/255, green: 23/255, blue: 34/255))
                .cornerRadius(16)
                .overlay(RoundedRectangle(cornerRadius: 16).stroke(Color.white.opacity(0.08), lineWidth: 1))

                // Nhập địa chỉ máy chủ thủ công (VPS Debian VN / Cloudflare Tunnel)
                VStack(alignment: .leading, spacing: 10) {
                    Text("NHẬP ĐỊA CHỈ MÁY CHỦ (VPS VN / TUNNEL)")
                        .font(.caption.bold())
                        .foregroundColor(.gray)

                    TextField("https://xxxx.trycloudflare.com hoặc http://ip:8080", text: $inputURL)
                        .keyboardType(.URL)
                        .autocapitalization(.none)
                        .disableAutocorrection(true)
                        .padding(12)
                        .background(Color(red: 10/255, green: 14/255, blue: 22/255))
                        .foregroundColor(.white)
                        .cornerRadius(10)
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.white.opacity(0.12), lineWidth: 1))

                    Button(action: connectManualURL) {
                        HStack {
                            Image(systemName: "play.fill")
                            Text("Vào Điện Thoại Đám Mây")
                                .fontWeight(.semibold)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 12)
                        .background(Color(red: 16/255, green: 185/255, blue: 129/255))
                        .foregroundColor(Color(red: 3/255, green: 34/255, blue: 23/255))
                        .cornerRadius(10)
                    }
                }
                .padding(16)
                .background(Color(red: 17/255, green: 23/255, blue: 34/255))
                .cornerRadius(16)
                .overlay(RoundedRectangle(cornerRadius: 16).stroke(Color.white.opacity(0.08), lineWidth: 1))

                // Lịch sử máy chủ đã lưu
                if !savedServers.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("MÁY CHỦ GẦN ĐÂY")
                            .font(.caption.bold())
                            .foregroundColor(.gray)

                        ForEach(savedServers, id: \.self) { srv in
                            HStack {
                                Button(action: { openServer(srv) }) {
                                    HStack {
                                        Circle()
                                            .fill(Color(red: 16/255, green: 185/255, blue: 129/255))
                                            .frame(width: 8, height: 8)
                                        Text(srv)
                                            .font(.footnote.monospaced())
                                            .foregroundColor(.white)
                                            .lineLimit(1)
                                            .truncationMode(.middle)
                                        Spacer()
                                        Image(systemName: "chevron.right")
                                            .font(.caption)
                                            .foregroundColor(.gray)
                                    }
                                }
                                Button(action: { removeSaved(srv) }) {
                                    Image(systemName: "trash")
                                        .font(.caption)
                                        .foregroundColor(.red.opacity(0.8))
                                        .padding(.leading, 8)
                                }
                            }
                            .padding(12)
                            .background(Color(red: 23/255, green: 32/255, blue: 48/255))
                            .cornerRadius(10)
                        }
                    }
                    .padding(16)
                    .background(Color(red: 17/255, green: 23/255, blue: 34/255))
                    .cornerRadius(16)
                    .overlay(RoundedRectangle(cornerRadius: 16).stroke(Color.white.opacity(0.08), lineWidth: 1))
                }
            }
            .padding(18)
        }
    }

    // =========================================================================
    // MÀN HÌNH ĐIỀU KHIỂN FULLSCREEN NATIVE WKWEBVIEW
    // =========================================================================
    private func playerView(url: URL) -> some View {
        ZStack(alignment: .topLeading) {
            CloudWebView(url: url, reloadTrigger: $reloadTrigger, isLoading: $webLoading)
                .ignoresSafeArea()

            if webLoading {
                VStack(spacing: 10) {
                    ProgressView()
                        .progressViewStyle(CircularProgressViewStyle(tint: .cyan))
                        .scaleEffect(1.2)
                    Text("Đang kết nối luồng siêu tốc Rust...")
                        .font(.caption.bold())
                        .foregroundColor(.white)
                }
                .padding(18)
                .background(Color.black.opacity(0.78))
                .cornerRadius(14)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }

            // Nút viên thuốc nổi nhỏ ở góc trên trái để thoát / tải lại
            HStack(spacing: 8) {
                Button(action: { withAnimation { showFloatingBar.toggle() } }) {
                    Image(systemName: showFloatingBar ? "xmark" : "square.grid.2x2.fill")
                        .font(.system(size: 13, weight: .bold))
                        .foregroundColor(.white)
                        .frame(width: 32, height: 32)
                        .background(Color.black.opacity(0.65))
                        .clipShape(Circle())
                        .overlay(Circle().stroke(Color.white.opacity(0.2), lineWidth: 1))
                }

                if showFloatingBar {
                    Button(action: { reloadTrigger += 1 }) {
                        Label("Tải lại", systemImage: "arrow.clockwise")
                            .font(.caption.bold())
                            .foregroundColor(.white)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .background(Color.black.opacity(0.75))
                            .cornerRadius(999)
                    }

                    Button(action: {
                        showFloatingBar = false
                        activeURL = nil
                    }) {
                        Label("Đổi máy", systemImage: "chevron.left")
                            .font(.caption.bold())
                            .foregroundColor(.white)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 7)
                            .background(Color(red: 239/255, green: 68/255, blue: 68/255).opacity(0.85))
                            .cornerRadius(999)
                    }
                }
            }
            .padding(.top, 8)
            .padding(.leading, 12)
        }
        .statusBar(hidden: true)
    }

    // =========================================================================
    // HELPERS
    // =========================================================================
    private func fetchLatestGitHubLiveURL() {
        guard let reqURL = URL(string: defaultLiveRawURL + "?t=\(Int(Date().timeIntervalSince1970))") else { return }
        fetchingLive = true
        errorMsg = nil

        URLSession.shared.dataTask(with: reqURL) { data, _, err in
            DispatchQueue.main.async {
                fetchingLive = false
                if let err = err {
                    errorMsg = "Không lấy được link: \(err.localizedDescription)"
                    return
                }
                guard let data = data,
                      let raw = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
                      raw.hasPrefix("http") else {
                    errorMsg = "Chưa có phiên Cloud Phone nào đang trực tuyến trên GitHub."
                    return
                }
                inputURL = raw
                openServer(raw)
            }
        }.resume()
    }

    private func connectManualURL() {
        var clean = inputURL.trimmingCharacters(in: .whitespacesAndNewlines)
        if clean.isEmpty {
            errorMsg = "Vui lòng nhập đường dẫn máy chủ Cloud Phone."
            return
        }
        if !clean.hasPrefix("http://") && !clean.hasPrefix("https://") {
            clean = "https://" + clean
        }
        openServer(clean)
    }

    private func openServer(_ raw: String) {
        guard let url = URL(string: raw) else {
            errorMsg = "Đường dẫn URL không hợp lệ."
            return
        }
        errorMsg = nil
        saveServer(raw)
        activeURL = url
    }

    private func loadSavedServers() {
        savedServers = UserDefaults.standard.stringArray(forKey: savedListKey) ?? []
        if let first = savedServers.first, inputURL.isEmpty {
            inputURL = first
        }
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
}
