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
        let pager = openReader(app, firstRow)
        let first = pager.value as? String
        XCTAssertNotNil(first)
        XCTAssertNotEqual(first, "")
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 10))

        XCTAssertTrue(swipe(pager, { $0.swipeLeft() }) { (pager.value as? String) != first })
        XCTAssertTrue(swipe(pager, { $0.swipeRight() }) { (pager.value as? String) == first })
    }

    /// The view hierarchy on one line: xcpretty, which formats CI's test
    /// output, prints only the first line of a failure message.
    @MainActor
    private func hierarchy(_ app: XCUIApplication) -> String {
        app.debugDescription.split(separator: "\n").joined(separator: " ⏎ ")
    }

    /// Taps `element` by its centre once it's on screen, ideally once it has
    /// stopped moving; false if it never shows up on screen within
    /// `timeout`. It never asks XCUITest whether the element is hittable:
    /// while an element is still animating in, that check (and `tap()`,
    /// which makes it) can fail the test outright with "Activation point
    /// invalid" (seen on CI with the Star swipe action and with article
    /// rows). Each look is one snapshot, as on a slow CI simulator every
    /// query can take a second or more. An element that is on screen but
    /// still moving when time runs out gets tapped anyway: CI once timed
    /// out on a Hide Read item that the hierarchy showed sitting still.
    @MainActor
    @discardableResult
    private func tapWhenSettled(
        _ app: XCUIApplication, _ element: XCUIElement, timeout: TimeInterval = 5
    ) -> Bool {
        let screen = app.frame
        func onScreen() -> CGRect? {
            guard let frame = try? element.snapshot().frame, !frame.isEmpty,
                screen.contains(CGPoint(x: frame.midX, y: frame.midY))
            else { return nil }
            return frame
        }
        let deadline = Date().addingTimeInterval(timeout)
        var last: CGRect?
        var frame = onScreen()
        while Date() < deadline, frame == nil || frame != last {
            RunLoop.current.run(until: Date().addingTimeInterval(0.25))
            last = frame
            frame = onScreen()
        }
        guard frame != nil else { return false }
        element.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
        return true
    }

    /// Taps the button named `name` once it's on screen. Swipe action and
    /// menu buttons appear only after an animation, and on a slow CI
    /// simulator an immediate tap can find nothing or be dropped.
    @MainActor
    private func tapButton(_ app: XCUIApplication, _ name: String) {
        let button = app.buttons[name].firstMatch
        XCTAssertTrue(button.waitForExistence(timeout: 5), "\(name) \(hierarchy(app))")
        XCTAssertTrue(tapWhenSettled(app, button), "\(name) never settled \(hierarchy(app))")
    }

    /// Opens the Filter menu and picks `item`. A tap on Filter while the
    /// list is still settling can be dropped, leaving the menu shut, so it
    /// tries the menu up to three times. Once the menu is open it never taps
    /// Filter again (the open menu covers it, and a second tap would shut
    /// it).
    @MainActor
    private func pickFilter(_ app: XCUIApplication, _ item: String) {
        let choice = app.buttons[item].firstMatch
        let filter = app.buttons["Filter"].firstMatch
        let exists = NSPredicate(format: "exists == true")
        for _ in 0..<3 {
            if !choice.exists {
                // Filter can keep moving for a while as the list settles
                // (after a swipe action or coming back from the reader), so
                // wait without failing and let the next try catch it.
                guard tapWhenSettled(app, filter, timeout: 10) else { continue }
                let shown = XCTNSPredicateExpectation(predicate: exists, object: choice)
                guard XCTWaiter().wait(for: [shown], timeout: 3) == .completed else { continue }
            }
            guard tapWhenSettled(app, choice, timeout: 3) else { continue }
            return
        }
        XCTFail("Filter menu never showed \(item) \(hierarchy(app))")
    }

    /// Taps `row` until the reader opens, up to three times. A tap that
    /// lands while the list is still settling after launch (or just after
    /// the Filter menu closes) can be dropped.
    @MainActor
    private func openReader(_ app: XCUIApplication, _ row: XCUIElement) -> XCUIElement {
        let pager = app.descendants(matching: .any)["reader-pager"].firstMatch
        for _ in 0..<3 {
            if tapWhenSettled(app, row), pager.waitForExistence(timeout: 10) { return pager }
        }
        XCTFail("The reader never opened \(hierarchy(app))")
        return pager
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
        let pager = openReader(app, sameArticle)
        // A back tap during the push animation can be dropped; try again.
        // Found by the system back button's identifier: the list's own bar
        // stays in the hierarchy under the reader, so "first nav bar button"
        // can be one of the list's buttons instead.
        let back = app.navigationBars.buttons["BackButton"].firstMatch
        XCTAssertTrue(back.waitForExistence(timeout: 5), hierarchy(app))
        for _ in 0..<3 where pager.exists {
            back.tap()
            _ = pager.waitForNonExistence(timeout: 5)
        }
        XCTAssertTrue(sameArticle.waitForExistence(timeout: 10), "Reading an article shouldn't pull it out of the list")

        pickFilter(app, "Hide Read")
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
        // A swipe right after launch can be dropped; swipe until Star shows.
        let star = app.buttons["Star"].firstMatch
        let starShown = NSPredicate(format: "exists == true")
        for _ in 0..<3 where !star.exists {
            firstRow.swipeLeft()
            _ = XCTWaiter().wait(for: [XCTNSPredicateExpectation(predicate: starShown, object: star)], timeout: 5)
        }
        tapButton(app, "Star")
        pickFilter(app, "Starred")

        let starred = app.descendants(matching: .any)["article-row"].firstMatch
        XCTAssertTrue(starred.waitForExistence(timeout: 5))
        let pager = openReader(app, starred)
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 10))

        XCTAssertTrue(swipe(pager, { $0.swipeLeft() }) { !pager.exists })
        XCTAssertTrue(starred.waitForExistence(timeout: 5))

        // The filter is remembered across launches; put back the default
        // (Unread) for the other tests.
        pickFilter(app, "Unread")
    }

    /// Tapping a feed in Subscriptions opens its page, and back returns to
    /// the list (it used to push the list again first).
    @MainActor
    func testSubscriptionTapOpensItsPage() {
        let app = XCUIApplication()
        app.launchArguments = ["-SrsslySampleData"]
        app.launch()

        // A tap just after launch can be dropped (seen on CI); try again.
        let list = app.buttons["Subscriptions"].firstMatch
        let subscriptions = app.navigationBars["Subscriptions"]
        XCTAssertTrue(list.waitForExistence(timeout: 5))
        for _ in 0..<3 where !subscriptions.exists {
            tapWhenSettled(app, list)
            _ = subscriptions.waitForExistence(timeout: 5)
        }
        XCTAssertTrue(subscriptions.exists, hierarchy(app))

        // A sample feed; its page is titled with the feed's name. A tap that
        // lands while the list is still sliding in can be dropped (seen on
        // CI with the row on screen), so it tries up to three times.
        let feedPage = app.navigationBars["xkcd"]
        for _ in 0..<3 where !feedPage.exists {
            tapWhenSettled(app, app.staticTexts["xkcd"].firstMatch)
            _ = feedPage.waitForExistence(timeout: 5)
        }
        XCTAssertTrue(feedPage.exists, hierarchy(app))
        XCTAssertFalse(app.navigationBars["Subscriptions"].exists, hierarchy(app))

        feedPage.buttons.element(boundBy: 0).tap()
        XCTAssertTrue(app.navigationBars["Subscriptions"].waitForExistence(timeout: 5), hierarchy(app))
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
        _ = openReader(app, firstRow)
        let feedName = app.buttons["reader-feed-title"].firstMatch
        XCTAssertTrue(feedName.waitForExistence(timeout: 15), hierarchy(app))
        let title = feedName.label
        // The reader's own bar is titled with the feed's name too, so wait
        // for the reader to go (it stays in the hierarchy until the push
        // animation ends) rather than for a bar with that title. A tap while
        // the reader is still settling can be dropped (seen on CI); try again.
        let pager = app.descendants(matching: .any)["reader-pager"].firstMatch
        for _ in 0..<3 where pager.exists {
            tapWhenSettled(app, feedName)
            _ = pager.waitForNonExistence(timeout: 5)
        }
        XCTAssertFalse(pager.exists, hierarchy(app))

        let feedList = app.navigationBars[title]
        XCTAssertTrue(feedList.waitForExistence(timeout: 5), hierarchy(app))
        // The feed's list loads its rows after the push, which can take a
        // while on a slow CI simulator.
        XCTAssertTrue(
            app.descendants(matching: .any)["article-row"].firstMatch.waitForExistence(timeout: 15), hierarchy(app))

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
