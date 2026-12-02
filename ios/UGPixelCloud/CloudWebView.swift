import SwiftUI
import WebKit

struct CloudWebView: UIViewRepresentable {
    let url: URL
    let edgeToEdgeFit: Bool
    @Binding var reloadTrigger: Int
    @Binding var isLoading: Bool

    func makeCoordinator() -> Coordinator {
        Coordinator(self)
    }

    private func buildAppURL() -> URL {
        guard var comps = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
            return url
        }
        var items = comps.queryItems ?? []
        if !items.contains(where: { $0.name == "app" }) {
            items.append(URLQueryItem(name: "app", value: "ios"))
        }
        comps.queryItems = items
        return comps.url ?? url
    }

    func makeUIView(context: Context) -> WKWebView {
        let config = WKWebViewConfiguration()
        config.allowsInlineMediaPlayback = true
        config.mediaTypesRequiringUserActionForPlayback = []
        config.allowsAirPlayForMediaPlayback = false
        config.allowsPictureInPictureMediaPlayback = false

        // Đồng bộ chế độ hiển thị Vừa khít / Tràn viền, chặn zoom iOS & ẩn hoàn toàn phần tử [hidden] (như badge AUTO)
        let fitValue = edgeToEdgeFit ? "fill" : "contain"
        let js = """
        try { localStorage.setItem('ug_display_fit', '\(fitValue)'); } catch(e) {}
        document.addEventListener('gesturestart', function(e) { e.preventDefault(); }, { passive: false });
        (function(){
          var st = document.createElement('style');
          st.textContent = '[hidden]{display:none!important;} html,body{width:100vw!important;height:100vh!important;height:100dvh!important;margin:0!important;padding:0!important;background:#000!important;overflow:hidden!important;}';
          (document.head || document.documentElement).appendChild(st);
        })();
        """
        let userScript = WKUserScript(source: js, injectionTime: .atDocumentEnd, forMainFrameOnly: true)
        let earlyScript = WKUserScript(
            source: "try { localStorage.setItem('ug_display_fit', '\(fitValue)'); } catch(e) {}",
            injectionTime: .atDocumentStart,
            forMainFrameOnly: true
        )
        config.userContentController.addUserScript(earlyScript)
        config.userContentController.addUserScript(userScript)

        let webView = WKWebView(frame: UIScreen.main.bounds, configuration: config)
        webView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        webView.navigationDelegate = context.coordinator
        webView.isOpaque = true
        webView.backgroundColor = .black
        webView.scrollView.backgroundColor = .black
        webView.scrollView.bounces = false
        webView.scrollView.isScrollEnabled = false
        webView.scrollView.showsVerticalScrollIndicator = false
        webView.scrollView.showsHorizontalScrollIndicator = false
        webView.scrollView.contentInsetAdjustmentBehavior = .never
        webView.allowsBackForwardNavigationGestures = false
        webView.allowsLinkPreview = false

        let target = buildAppURL()
        context.coordinator.lastReload = reloadTrigger
        context.coordinator.lastFit = edgeToEdgeFit
        context.coordinator.loadedURL = target
        webView.load(URLRequest(url: target, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 20))
        return webView
    }

    func updateUIView(_ webView: WKWebView, context: Context) {
        let target = buildAppURL()
        if context.coordinator.lastFit != edgeToEdgeFit {
            context.coordinator.lastFit = edgeToEdgeFit
            let fitValue = edgeToEdgeFit ? "fill" : "contain"
            webView.evaluateJavaScript("try { localStorage.setItem('ug_display_fit', '\(fitValue)'); } catch(e) {}", completionHandler: nil)
        }
        if context.coordinator.loadedURL != target {
            context.coordinator.loadedURL = target
            webView.load(URLRequest(url: target, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 20))
        } else if context.coordinator.lastReload != reloadTrigger {
            context.coordinator.lastReload = reloadTrigger
            webView.reload()
        }
    }

    final class Coordinator: NSObject, WKNavigationDelegate {
        var parent: CloudWebView
        var lastReload: Int = 0
        var lastFit: Bool = true
        var loadedURL: URL?

        init(_ parent: CloudWebView) {
            self.parent = parent
        }

        func webView(_ webView: WKWebView, didStartProvisionalNavigation navigation: WKNavigation!) {
            DispatchQueue.main.async { self.parent.isLoading = true }
        }

        func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
            DispatchQueue.main.async { self.parent.isLoading = false }
        }

        func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
            DispatchQueue.main.async { self.parent.isLoading = false }
        }

        func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
            DispatchQueue.main.async { self.parent.isLoading = false }
        }
    }
}
