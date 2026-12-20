import SwiftUI
import WebKit

@main
struct ChimonMobileTest: App {
    private let endpoint = URL(string: "https://mobile-test.example.invalid/mobile")!
    var body: some Scene { WindowGroup { ChimonPortal(endpoint: endpoint) } }
}

struct ChimonPortal: UIViewRepresentable {
    let endpoint: URL
    func makeCoordinator() -> Coordinator { Coordinator(endpoint: endpoint) }
    func makeUIView(context: Context) -> WKWebView {
        let view = WKWebView(frame: .zero)
        view.navigationDelegate = context.coordinator
        if endpoint.scheme == "https", endpoint.host != nil, endpoint.path == "/mobile", endpoint.user == nil {
            view.load(URLRequest(url: endpoint))
        }
        return view
    }
    func updateUIView(_ view: WKWebView, context: Context) {}
    final class Coordinator: NSObject, WKNavigationDelegate {
        let endpoint: URL
        init(endpoint: URL) { self.endpoint = endpoint }
        func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
            guard let url = action.request.url, url.scheme == "https", url.user == nil,
                  url.host?.lowercased() == endpoint.host?.lowercased(),
                  (url.port ?? 443) == (endpoint.port ?? 443), url.path == "/mobile" else {
                decisionHandler(.cancel); return
            }
            decisionHandler(.allow)
        }
    }
}
