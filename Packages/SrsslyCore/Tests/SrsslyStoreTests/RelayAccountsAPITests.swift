import CryptoKit
import Foundation
import Testing
@testable import SrsslyStore

struct RelayAccountsAPITests {
    typealias FakeTransport = RelayClientTests.FakeTransport

    @Test func signUpSendsTheRecordAsIsWithTheInvite() async throws {
        let transport = FakeTransport([(201, #"{"revision":1}"#)])
        let client = RelayClient(signer: RelayClientTests.FakeSigner(), transport: transport.send)
        try await client.createAccount(keysJSON: #"{"format":4}"#, invite: " abc_-\n")
        let request = try #require(transport.requests.first)
        #expect(request.url?.path() == "/v1/accounts" && request.httpMethod == "POST")
        #expect(String(decoding: request.httpBody!, as: UTF8.self) == #"{"keys":{"format":4},"invite":"abc_-"}"#)

        let open = FakeTransport([(201, "{}")])
        try await RelayClient(signer: RelayClientTests.FakeSigner(), transport: open.send)
            .createAccount(keysJSON: "{}", invite: "")
        #expect(String(decoding: open.requests[0].httpBody!, as: UTF8.self) == #"{"keys":{}}"#)
    }

    @Test func findsAnAccountByPasskeyUnsigned() async throws {
        let transport = FakeTransport([(200, #"{"account":"AAAA","revision":3,"keys":{"format":4}}"#)])
        let client = RelayClient(signer: nil, transport: transport.send)
        let keys = try await client.keysForPasskey(credentialID: Data([1, 2, 3]))
        #expect(keys == #"{"format":4}"#)
        let hash = Data(SHA256.hash(data: Data([1, 2, 3]))).base64URL
        #expect(transport.requests[0].url?.path() == "/v1/passkeys/\(hash)")
    }

    @Test func writesTheKeyringOnce() async throws {
        let relay = FakeRelay()
        try await relay.client.createKeyring(Data([1]))
        #expect(relay.records[RelaySync.keyringID]?.body == Data([1]))
        await #expect(throws: RelayError.self) { try await relay.client.createKeyring(Data([2])) }
    }
}
