-- Schema version 2: invite tokens for SRSSLY_REGISTRATION=invite. Only the
-- SHA-256 of each token is kept; a sign-up deletes the one it used.
CREATE TABLE invites (
    token_hash BLOB PRIMARY KEY,
    created INTEGER NOT NULL
) STRICT;
