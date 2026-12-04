import Foundation
import SrsslyKeys
import SrsslyStore

// SrsslyStore's relay sync doesn't link the Rust key core; these adapt the
// SrsslyKeys session and record keys to its protocols.

struct SessionSigner: RelaySigner {
    let session: Session

    func headers(method: String, origin: String, pathAndQuery: String, body: Data, time: UInt64) -> [String: String] {
        let signed = session.signRequest(method: method, origin: origin, pathAndQuery: pathAndQuery, body: body, time: time)
        return [
            "Srssly-Account": signed.account,
            "Srssly-Time": signed.time,
            "Srssly-Nonce": signed.nonce,
            "Srssly-Signature": signed.signature,
        ]
    }
}

struct SessionKeys: RelayKeys {
    let session: Session

    func openKeyring(_ body: Data) throws -> any RecordSealer {
        RecordKeysSealer(keys: try session.openRecordKeys(keyringBody: body))
    }
}

struct RecordKeysSealer: RecordSealer {
    let keys: RecordKeys

    func recordID(name: String) -> Data { keys.recordId(name: name) }

    func seal(name: String, content: Data) throws -> (id: Data, body: Data) {
        let sealed = try keys.seal(name: name, content: content)
        return (sealed.id, sealed.body)
    }

    func open(id: Data, body: Data) throws -> Data { try keys.open(id: id, body: body) }
}
