"""Independent reference for the known-answer tests in srssly-keys.

Run with `python3 scripts/known_answers.py` (needs the `cryptography` package).
It reimplements the key derivations from their specs, so the Rust tests are
not checked against themselves.
"""

import hashlib
import hmac

from cryptography.hazmat.primitives import serialization as s
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey, X25519PublicKey
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

H = lambda k, m: hmac.new(k, m, hashlib.sha256).digest()


def hkdf(salt, ikm, info, n):
    prk = H(salt, ikm)
    out, t, i = b"", b"", 1
    while len(out) < n:
        t = H(prk, t + info + bytes([i]))
        out += t
        i += 1
    return out[:n]


raw = lambda k: k.public_bytes(s.Encoding.Raw, s.PublicFormat.Raw)
root = bytes(range(32))
acct = bytes([7] * 16)
salt = b"srssly/v1/root/" + acct
results = {
    "key_check": hkdf(salt, root, b"key-check", 16),
    "data_key": hkdf(salt, root, b"data-key", 32),
    "auth_public": raw(
        Ed25519PrivateKey.from_private_bytes(hkdf(salt, root, b"auth-key", 32)).public_key()
    ),
    "device_seal": "01030303030303030303030303078b2399fd8b62bc9ce56fbf79a58ab824c384e9b314a4126b56793ea87ec4f484af94c7766c2ee948420c58bc1a4d4d",
    "ctap_salt": hashlib.sha256(b"WebAuthn PRF\x00" + b"srssly/v1/passkey-prf").digest(),
}
results["prf"] = H(bytes([9] * 32), results["ctap_salt"])

# RFC 9180 DeriveKeyPair for DHKEM(X25519, HKDF-SHA256)
SUITE = b"KEM" + (0x20).to_bytes(2, "big")


def labeled_extract(salt, label, ikm, suite=SUITE):
    return H(salt or bytes(32), b"HPKE-v1" + suite + label + ikm)


def labeled_expand(prk, label, info, length, suite=SUITE):
    labeled_info = length.to_bytes(2, "big") + b"HPKE-v1" + suite + label + info
    out, t, i = b"", b"", 1
    while len(out) < length:
        t = H(prk, t + labeled_info + bytes([i]))
        out += t
        i += 1
    return out[:length]


def passkey_key_pair(prf):
    ikm = hkdf(b"srssly/v1/passkey-kem", prf, b"x25519", 32)
    sk = labeled_expand(labeled_extract(b"", b"dkp_prk", ikm), b"sk", b"", 32)
    return X25519PrivateKey.from_private_bytes(sk)


passkey_sk = passkey_key_pair(results["prf"])
results["passkey_public"] = raw(passkey_sk.public_key())

# RFC 9180 base-mode open (DHKEM X25519, HKDF-SHA256, AES-256-GCM) of the
# wrapped secret pinned in wrap.rs: it must give back the test root secret.
HPKE_SUITE = b"HPKE" + bytes([0, 0x20, 0, 1, 0, 2])
enc = bytes.fromhex("e8f3de694a8a6baf4c8f79d68597e65ff59dcb94b3745d59b168f1dca8058945")
ciphertext = bytes.fromhex(
    "8f8c21b665f61dd66c8a9be940cc1725be895afb1396bcdbef7180b46bd501a1032294190c7c185aa8d17468ed94e81d"
)
dh = passkey_sk.exchange(X25519PublicKey.from_public_bytes(enc))
shared = labeled_expand(
    labeled_extract(b"", b"eae_prk", dh), b"shared_secret", enc + results["passkey_public"], 32
)
info = b"srssly/v1/root-wrap"
context = (
    b"\x00"
    + labeled_extract(b"", b"psk_id_hash", b"", HPKE_SUITE)
    + labeled_extract(b"", b"info_hash", info, HPKE_SUITE)
)
secret = labeled_extract(shared, b"secret", b"", HPKE_SUITE)
key = labeled_expand(secret, b"key", context, 32, HPKE_SUITE)
nonce = labeled_expand(secret, b"base_nonce", context, 12, HPKE_SUITE)
aad = b"srssly/v1/root-wrap/" + acct + (0).to_bytes(4, "big") + hashlib.sha256(b"cred").digest()
results["unwrapped_root"] = AESGCM(key).decrypt(nonce, ciphertext, aad)

# Key record authentication (account.rs): the passkey binding at epoch 0 and
# the epoch-1 link signed by epoch 0's auth key. Fields are length-prefixed.
def transcript(label, *fields):
    return b"".join(len(f).to_bytes(4, "big") + f for f in (label, *fields))


def epoch_values(root):
    """Key check, auth key and record key for one epoch's root."""
    key = lambda info: Ed25519PrivateKey.from_private_bytes(hkdf(salt, root, info, 32))
    return hkdf(salt, root, b"key-check", 16), key(b"auth-key"), key(b"record-key")


key_check0, auth0, record0 = epoch_values(root)
results["record_public"] = raw(record0.public_key())
binding_key = hkdf(b"srssly/v1/passkey-kem", results["prf"], b"binding-mac", 32)
results["binding"] = H(
    binding_key,
    transcript(
        b"srssly/v3/binding",
        acct,
        (0).to_bytes(4, "big"),
        key_check0,
        raw(auth0.public_key()),
        raw(record0.public_key()),
        hashlib.sha256(b"cred").digest(),
        results["passkey_public"],
    ),
)
# The recovery key (recovery.rs) stands in for a PRF output; its slot's
# binding (account.rs) has a label of its own and no credential hash.
recovery_prf = hkdf(b"srssly/v4/recovery-key", bytes(range(0x40, 0x60)), b"prf", 32)
results["recovery_prf"] = recovery_prf
results["recovery_lookup_id"] = hkdf(
    b"srssly/v4/recovery-key", bytes(range(0x40, 0x60)), b"lookup", 32
)
results["recovery_public"] = raw(passkey_key_pair(recovery_prf).public_key())
results["recovery_binding"] = H(
    hkdf(b"srssly/v1/passkey-kem", recovery_prf, b"binding-mac", 32),
    transcript(
        b"srssly/v4/recovery-binding",
        acct,
        (0).to_bytes(4, "big"),
        key_check0,
        raw(auth0.public_key()),
        raw(record0.public_key()),
        results["recovery_public"],
    ),
)
# Epoch links are signed by the previous epoch's record key, not its auth key.
key_check1, auth1, record1 = epoch_values(bytes(range(1, 33)))
results["link_signature"] = record0.sign(
    transcript(
        b"srssly/v3/link",
        acct,
        (1).to_bytes(4, "big"),
        key_check1,
        raw(auth1.public_key()),
        raw(record1.public_key()),
    )
)

# A relay request signature (keys.rs): by the auth key, under its own label.
results["relay_auth_signature"] = auth0.sign(transcript(b"srssly/v3/relay-auth", b"challenge"))

# A full relay request signature (request.rs, docs/sync-protocol.md).
results["request_signature"] = auth0.sign(
    transcript(
        b"srssly/v3/relay-auth",
        transcript(
            b"srssly/v4/request",
            b"POST",
            b"https://srssly.purplehatstands.com",
            b"/v1/records",
            acct,
            (1_800_000_000).to_bytes(8, "big"),
            bytes([5] * 16),
            hashlib.sha256(b"{}").digest(),
        ),
    )
)

# A sync record ID (record.rs): HMAC-SHA256 of the record name under the
# account's record ID key, here the bytes 1..=32.
results["record_id"] = hmac.new(
    bytes(range(1, 33)), b"0b1a3f3e-2b0c-5d8e-9f10-6c2a1b3c4d5e", hashlib.sha256
).digest()

# A sealed sync record body (envelope.rs): format 1, epoch 2, nonce 4*12,
# then AES-256-GCM over (length u32, content, zeros) padded to 256 bytes.
content = b'{"isRead":true}'
epoch = (2).to_bytes(4, "big")
padded = len(content).to_bytes(4, "big") + content
padded += bytes(256 - 1 - 4 - 12 - 16 - len(padded))
nonce = bytes([4] * 12)
results["record_body"] = (
    b"\x01"
    + epoch
    + nonce
    + AESGCM(hkdf(salt, root, b"data-key", 32)).encrypt(
        nonce, padded, transcript(b"srssly/v4/record-body", acct, bytes([9] * 32), epoch)
    )
)

# The root sealed for one device (device.rs): format 1, nonce 3*12, then
# AES-256-GCM under HKDF(salt = label, ikm = device secret 0x50.., info =
# context) over the root, bound to the account.
device_label = b"srssly/v4/device-seal"
device_nonce = bytes([3] * 12)
results["device_seal"] = (
    b"\x01"
    + device_nonce
    + AESGCM(hkdf(device_label, bytes(range(0x50, 0x70)), b"ephemeral", 32)).encrypt(
        device_nonce, root, transcript(device_label, acct)
    )
)

# The same values are pinned in the Rust tests.
EXPECTED = {
    "key_check": "7d745637d079f47074bfa7e55b88b32e",
    "data_key": "cd83ad81a9fdd0261d66adc35de901016197cef3917079477a6153a7e1fd1678",
    "record_public": "df17e1a5211dfd7f8f494db321d717cb2b30118c1ffa02f364553a991f2584c0",
    "auth_public": "b73c2d802b74e5438e51c49cbab6873ba403e6a67ceea29abe902a4a72bd3172",
    "prf": "0763ce60a3fe189c114c48cf3a5ef43bbe48429e10c6384a67de5ead8a96e1f9",
    "passkey_public": "3819b8a928132364538f0874ebacc1d03b551b8e2d1c3c0af8163d0209babd3e",
    "unwrapped_root": root.hex(),
    "binding": "b0a1c7c129c5b92c2236d1cdc7c0b0d358e6be5df316dde7b65eaab0114d1fab",
    "link_signature": "82b9ee112d049cd2de6c9b354a838ac9a0ad1db9be09a5f75ccec15f68961ed0103a873418d8369b795e6c041b3ae9be25560c6ce051fcefc825822f259b200e",
    "relay_auth_signature": "b7c2ef0b393ecc7eacd8830aeaf0be382b966cb6b6c9c7a130a92b7fe4503014d98a171d75182b3ea7b8e6f292320bfd3014b2de42784cb6bf9cfc2fc5e7a70a",
    "recovery_prf": "d393d5b0bc63b4294bd9331750a9d9c65b39a105c89238e18370fbf0471cb83d",
    "recovery_lookup_id": "48d5ea1e7e3d7070969f0418c155211db09005e971fdacf88f51213d29eb3c39",
    "recovery_public": "b127f32765d2ec7174795f40c6e9ae5ed69cd2429cbcf4dd7404e34a483a632e",
    "recovery_binding": "c1280c7bdff32c1a00ac943cf29f7f792e934ae89131c84beb4daf719c4f7fab",
    "request_signature": "6835867ed8181b2b24125afb31a55ac980b07a30eccae821eee8ea249e2f36d2486215d10e41fb7bf1997ebd5ffc56102bd6fe633fff3f7a81b60da1c37f9804",
    "record_id": "8b9473eea2e82e338a8f673c590a4816849d722f0852c1bb05d84521d7b3905b",
    "record_body": "01000000020404040404040404040404046a6d9510ca21d3ccf1ccd74fac52c5da165d227d8f468549d836dc3425d5063285d4f58a370897e056e599ae529cf6b992ee3f2f79dc0a28a6e3b250a3b6e5ba9dcd263be4b3e9a3425e725cd1a4f75b6ed29e539b79344226c059645e3c5ea1d978dfeb17ee5886c22a5c22166ce90bebc5427d9671fdaf130b9287aecde1e43ae21cf04ba2833e003d90e81aecca7e5f5c59e63361a454ddcca14c7b6c0392a3dbeab3ce88623d271105bfe3cff4a705e451c93e8d9b9f6bbb04508ae21458a92ede7ed2739b49c8bc63e12020fb575a92e7a50fe5c8f9ab89a651f72887a6081c41d10d60f9bc204b1d90809c45",
    "device_seal": "01030303030303030303030303078b2399fd8b62bc9ce56fbf79a58ab824c384e9b314a4126b56793ea87ec4f484af94c7766c2ee948420c58bc1a4d4d",
    "ctap_salt": "09cfa2c104ea19b7a59f9472b2b6fd18194db1b560fa3bff1add23bfdd921a42",
}

failed = False
for name, value in results.items():
    ok = value.hex() == EXPECTED[name]
    failed |= not ok
    print(f"{'ok  ' if ok else 'FAIL'} {name} {value.hex()}")
raise SystemExit(1 if failed else 0)
