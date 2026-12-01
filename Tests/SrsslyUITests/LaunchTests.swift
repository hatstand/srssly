import XCTest

final class LaunchTests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// The first frame should already show articles from the local store:
    /// no splash, no spinner, no waiting for the network.
    @MainActor
    func testFirstFrameShowsStoredArticles() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        let firstRow = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(firstRow.waitForExistence(timeout: 5))
        XCTAssertFalse(app.activityIndicators.firstMatch.exists, "Launch should never show a loading spinner")
    }

    /// Tapping an article opens the reader.
    @MainActor
    func testOpeningAnArticleShowsTheReader() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        let firstRow = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(firstRow.waitForExistence(timeout: 5))
        firstRow.tap()
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 5))
    }

    /// Swiping left in the reader moves to the next article in the list.
    @MainActor
    func testSwipingMovesBetweenArticles() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        let firstRow = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(firstRow.waitForExistence(timeout: 5))
        firstRow.tap()
        let pager = app.descendants(matching: .any)["reader-pager"].firstMatch
        XCTAssertTrue(pager.waitForExistence(timeout: 15))
        let first = pager.value as? String
        XCTAssertNotNil(first)
        XCTAssertNotEqual(first, "")
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 10))

        XCTAssertTrue(swipe(pager, { $0.swipeLeft() }) { (pager.value as? String) != first })
        XCTAssertTrue(swipe(pager, { $0.swipeRight() }) { (pager.value as? String) == first })
    }

    /// Taps the button named `name` once it's on screen and hittable. Swipe
    /// action and menu buttons appear only after an animation, and on a slow
    /// CI simulator an immediate tap can find nothing or be dropped.
    @MainActor
    private func tapButton(_ app: XCUIApplication, _ name: String) {
        let button = app.buttons[name].firstMatch
        let ready = XCTNSPredicateExpectation(
            predicate: NSPredicate(format: "exists == true AND hittable == true"), object: button)
        XCTAssertEqual(XCTWaiter().wait(for: [ready], timeout: 5), .completed, name)
        button.tap()
    }

    /// Swipes `pager` until `done` holds, up to three times. On a slow CI
    /// simulator a swipe that lands while the push animation or the first
    /// page's layout is still running can be dropped, so one isn't enough.
    @MainActor
    private func swipe(
        _ pager: XCUIElement, _ gesture: (XCUIElement) -> Void, until done: @escaping () -> Bool
    ) -> Bool {
        for _ in 0..<3 {
            // A late swipe from the last try may have landed since.
            if done() { return true }
            gesture(pager)
            let settled = XCTNSPredicateExpectation(
                predicate: NSPredicate { _, _ in done() }, object: nil)
            if XCTWaiter().wait(for: [settled], timeout: 5) == .completed {
                return true
            }
        }
        return false
    }

    /// The list hides read articles, but one just read in the reader stays
    /// put on coming back, until the list is told to hide it.
    @MainActor
    func testReadArticleStaysUntilHidden() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData", "-timelineFilter", "unread"]
        app.launch()

        let firstRow = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(firstRow.waitForExistence(timeout: 5))
        let title = firstRow.label
        // Found by label: cells are reused, so the first row in the
        // hierarchy isn't always the top one on screen.
        let sameArticle = app.descendants(matching: .any).matching(identifier: "article-row")
            .matching(NSPredicate(format: "label == %@", title)).firstMatch
        // Opening it marks it read. (Swipe actions are avoided here: a fast
        // swipe can fire the action without showing its button.)
        sameArticle.tap()
        XCTAssertTrue(app.descendants(matching: .any)["reader-pager"].firstMatch.waitForExistence(timeout: 15))
        app.navigationBars.buttons.element(boundBy: 0).tap()
        XCTAssertTrue(sameArticle.waitForExistence(timeout: 5), "Reading an article shouldn't pull it out of the list")

        tapButton(app, "Filter")
        tapButton(app, "Hide Read")
        XCTAssertTrue(sameArticle.waitForNonExistence(timeout: 5), "Hide Read should remove it")
    }

    /// Swiping past the last article closes the reader, back to the list.
    @MainActor
    func testSwipingPastTheLastArticleReturnsToTheList() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        // Star one article and show only starred ones, so it's the last.
        let firstRow = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(firstRow.waitForExistence(timeout: 5))
        firstRow.swipeLeft()
        for name in ["Star", "Filter", "Starred"] {
            tapButton(app, name)
        }

        let starred = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(starred.waitForExistence(timeout: 5))
        starred.tap()
        let pager = app.descendants(matching: .any)["reader-pager"].firstMatch
        XCTAssertTrue(pager.waitForExistence(timeout: 15))
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 10))

        XCTAssertTrue(swipe(pager, { $0.swipeLeft() }) { !pager.exists })
        XCTAssertTrue(starred.waitForExistence(timeout: 5))

        // The filter is remembered across launches; put back the default
        // (Unread) for the other tests.
        tapButton(app, "Filter")
        tapButton(app, "Unread")
    }

    /// Tapping a feed in Subscriptions opens its page, and back returns to
    /// the list (it used to push the list again first).
    @MainActor
    func testSubscriptionTapOpensItsPage() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        let list = app.buttons["Subscriptions"].firstMatch
        XCTAssertTrue(list.waitForExistence(timeout: 5))
        list.tap()
        XCTAssertTrue(app.navigationBars["Subscriptions"].waitForExistence(timeout: 5))

        // A sample feed; its page is titled with the feed's name.
        app.staticTexts["xkcd"].firstMatch.tap()
        let feedPage = app.navigationBars["xkcd"]
        XCTAssertTrue(feedPage.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.navigationBars["Subscriptions"].exists, app.debugDescription)

        feedPage.buttons.element(boundBy: 0).tap()
        XCTAssertTrue(app.navigationBars["Subscriptions"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(feedPage.exists)
    }

    /// Tapping the feed's name in the reader opens that feed's articles,
    /// and back returns to the article.
    @MainActor
    func testReaderFeedNameOpensItsArticles() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        let firstRow = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(firstRow.waitForExistence(timeout: 5))
        firstRow.tap()
        let feedName = app.buttons["reader-feed-title"].firstMatch
        XCTAssertTrue(feedName.waitForExistence(timeout: 15), app.debugDescription)
        let title = feedName.label
        feedName.tap()

        let feedList = app.navigationBars[title]
        XCTAssertTrue(feedList.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.descendants(matching: .any)["article-row"].firstMatch.waitForExistence(timeout: 5))
        // The reader stays in the hierarchy until the push animation ends.
        let pager = app.descendants(matching: .any)["reader-pager"].firstMatch
        XCTAssertTrue(pager.waitForNonExistence(timeout: 5))

        let back = feedList.buttons.element(boundBy: 0)
        XCTAssertTrue(back.waitForExistence(timeout: 5))
        back.tap()
        XCTAssertTrue(pager.waitForExistence(timeout: 10))
    }

    /// Records launch time. Set a baseline in Xcode (Report navigator) to make
    /// this fail on regressions; on CI it just records.
    @MainActor
    func testLaunchPerformance() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        measure(metrics: [XCTApplicationLaunchMetric(waitUntilResponsive: true)]) {
            app.launch()
        }
    }
}
