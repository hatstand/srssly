import Foundation
import Testing
@testable import SrsslyStore

struct RelayRecordTests {
    static let id = UUID(uuidString: "6BA7B810-9DAD-11D1-80B4-00C04FD430C8")!
    static let subscription = RelayRecord(.subscription(id, SubscriptionFields(
        feedURL: "https://xkcd.com/atom.xml", siteURL: nil, title: "xkcd", folder: "Comics",
        sortKey: "n", cacheMode: "automatic", addedAt: Date(timeIntervalSince1970: 1_700_000_000.123_4)
    )), modifiedAt: Date(timeIntervalSince1970: 1_700_000_001.5))

    @Test func subscriptionsEncodeAsDocumented() throws {
        let json = String(decoding: try Self.subscription.encoded(), as: UTF8.self)
        #expect(json == #"{"addedAtMs":1700000000123,"cacheMode":"automatic","feedURL":"https://xkcd.com/atom.xml","folder":"Comics","id":"6ba7b810-9dad-11d1-80b4-00c04fd430c8","modifiedAtMs":1700000001500,"sortKey":"n","title":"xkcd","type":"subscription"}"#)
        #expect(Self.subscription.name == "6ba7b810-9dad-11d1-80b4-00c04fd430c8")
    }

    @Test func articleStatesEncodeAsDocumented() throws {
        let record = RelayRecord(
            .articleState(key: "6ba7b810-9dad-11d1-80b4-00c04fd430c8:abc", ArticleStateFields(isRead: true, isStarred: false)),
            modifiedAt: Date(timeIntervalSince1970: 2)
        )
        let json = String(decoding: try record.encoded(), as: UTF8.self)
        #expect(json == #"{"isRead":true,"isStarred":false,"key":"6ba7b810-9dad-11d1-80b4-00c04fd430c8:abc","modifiedAtMs":2000,"type":"articleState"}"#)
        #expect(try RelayRecord(decoding: record.encoded()) == record)
        #expect(record.name == "6ba7b810-9dad-11d1-80b4-00c04fd430c8:abc")
    }

    @Test func roundTripsToTheMillisecond() throws {
        let decoded = try RelayRecord(decoding: Self.subscription.encoded())
        #expect(decoded == Self.subscription)
        guard case .subscription(_, let fields) = decoded.content else { Issue.record(); return }
        #expect(fields.addedAt == Date(timeIntervalSince1970: 1_700_000_000.123))
    }

    @Test func missingOptionalFieldsTakeDefaults() throws {
        let json = #"{"type":"subscription","id":"6ba7b810-9dad-11d1-80b4-00c04fd430c8","feedURL":"https://a.example/feed","modifiedAtMs":0,"extra":1}"#
        guard case .subscription(_, let fields) = try RelayRecord(decoding: Data(json.utf8)).content else {
            Issue.record(); return
        }
        #expect(fields.title == "" && fields.sortKey == "n" && fields.cacheMode == "automatic")
    }

    @Test func refusesUnknownTypesAndMissingNames() {
        #expect(throws: RelayRecordError.unknownType("folder")) {
            try RelayRecord(decoding: Data(#"{"type":"folder","modifiedAtMs":0}"#.utf8))
        }
        #expect(throws: RelayRecordError.missingField) {
            try RelayRecord(decoding: Data(#"{"type":"articleState","modifiedAtMs":0}"#.utf8))
        }
    }
}
