import SwiftSoup

/// Turns a snippet of HTML into the text a person would see.
///
/// Feed titles are often HTML whatever the spec says: Google Alerts escapes
/// them twice (`&amp;#39;`) and bolds the search terms (`&lt;b&gt;`), and
/// many RSS feeds put escaped entities in `<title>`.
enum HTMLText {
    /// `html` with tags dropped, entities decoded and whitespace collapsed.
    static func plain(_ html: String) -> String {
        // Most titles are already plain; skip the parser for them.
        guard html.contains("&") || html.contains("<") else { return html }
        return (try? SwiftSoup.parseBodyFragment(html).text()) ?? html
    }
}
