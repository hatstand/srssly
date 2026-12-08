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

    /// Taps the button named `name` once it's on screen. Swipe action and
    /// menu buttons appear only after an animation, and on a slow CI
    /// simulator an immediate tap can find nothing or be dropped. XCUITest
    /// can also call a button on screen unhittable for a while (seen on CI
    /// with a fully revealed Star swipe action), so after 3 s it taps the
    /// button by its position instead.
    @MainActor
    private func tapButton(_ app: XCUIApplication, _ name: String) {
        let button = app.buttons[name].firstMatch
        XCTAssertTrue(button.waitForExistence(timeout: 5), "\(name) \(hierarchy(app))")
        let ready = XCTNSPredicateExpectation(
            predicate: NSPredicate(format: "exists == true AND hittable == true"), object: button)
        if XCTWaiter().wait(for: [ready], timeout: 3) == .completed {
            button.tap()
        } else {
            button.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
        }
    }

    /// Opens the Filter menu and picks `item`. A tap on Filter while the
    /// list is still settling can be dropped, leaving the menu shut, so it
    /// tries the menu up to three times. Once the menu is open it never taps
    /// Filter again (the open menu covers it, and a second tap would shut
    /// it); an item that is shown but still animating in gets tapped by its
    /// position.
    @MainActor
    private func pickFilter(_ app: XCUIApplication, _ item: String) {
        let choice = app.buttons[item].firstMatch
        let filter = app.buttons["Filter"].firstMatch
        let hittable = NSPredicate(format: "exists == true AND hittable == true")
        let exists = NSPredicate(format: "exists == true")
        for _ in 0..<3 {
            if !choice.exists {
                // Filter can stay unhittable for a while as the list settles
                // (after a swipe action or coming back from the reader), so
                // wait without failing and let the next try catch it.
                let filterReady = XCTNSPredicateExpectation(predicate: hittable, object: filter)
                guard XCTWaiter().wait(for: [filterReady], timeout: 10) == .completed else { continue }
                filter.tap()
                let shown = XCTNSPredicateExpectation(predicate: exists, object: choice)
                guard XCTWaiter().wait(for: [shown], timeout: 3) == .completed else { continue }
            }
            let ready = XCTNSPredicateExpectation(predicate: hittable, object: choice)
            if XCTWaiter().wait(for: [ready], timeout: 3) == .completed {
                choice.tap()
            } else {
                choice.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
            }
            return
        }
        XCTFail("Filter menu never showed \(item) \(hierarchy(app))")
    }

    /// Taps `row` until the reader opens, up to three times. A tap that
    /// lands while the list is still settling after launch can be dropped.
    /// Just after the Filter menu closes, XCUITest can call a row on screen
    /// unhittable (seen on CI with the only Starred row), and `tap()` then
    /// fails the test, so after 5 s it taps the row by its position instead.
    @MainActor
    private func openReader(_ app: XCUIApplication, _ row: XCUIElement) -> XCUIElement {
        let pager = app.descendants(matching: .any)["reader-pager"].firstMatch
        let hittable = NSPredicate(format: "exists == true AND hittable == true")
        for _ in 0..<3 {
            let ready = XCTNSPredicateExpectation(predicate: hittable, object: row)
            if XCTWaiter().wait(for: [ready], timeout: 5) == .completed {
                row.tap()
            } else {
                row.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
            }
            if pager.waitForExistence(timeout: 10) { return pager }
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

        let list = app.buttons["Subscriptions"].firstMatch
        XCTAssertTrue(list.waitForExistence(timeout: 5))
        list.tap()
        XCTAssertTrue(app.navigationBars["Subscriptions"].waitForExistence(timeout: 5))

        // A sample feed; its page is titled with the feed's name. A tap that
        // lands while the list is still sliding in can be dropped (seen on
        // CI with the row on screen), so it tries up to three times.
        let feedPage = app.navigationBars["xkcd"]
        for _ in 0..<3 where !feedPage.exists {
            app.staticTexts["xkcd"].firstMatch.tap()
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
        feedName.tap()

        let feedList = app.navigationBars[title]
        XCTAssertTrue(feedList.waitForExistence(timeout: 5), hierarchy(app))
        // The feed's list loads its rows after the push, which can take a
        // while on a slow CI simulator.
        XCTAssertTrue(
            app.descendants(matching: .any)["article-row"].firstMatch.waitForExistence(timeout: 15), hierarchy(app))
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
