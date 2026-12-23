-- Protected host records share the domain commit but never enter portable exports.
CREATE TABLE delegations (
    grant_id TEXT NOT NULL,
    peer_op TEXT NOT NULL,
    principal TEXT NOT NULL,
    issue TEXT NOT NULL,
    effect TEXT NOT NULL CHECK(effect IN ('review','progress')),
    fingerprint TEXT NOT NULL,
    internal_op TEXT NOT NULL UNIQUE,
    method TEXT NOT NULL,
    committime INTEGER NOT NULL,
    peer_comment TEXT,
    internal_comment TEXT,
    receipt BLOB NOT NULL,
    UNIQUE(grant_id,peer_comment),
    PRIMARY KEY(grant_id,peer_op)
) STRICT, WITHOUT ROWID;
CREATE TABLE sync_record (
    id INTEGER PRIMARY KEY CHECK (id=1),
    version INTEGER NOT NULL CHECK(version>0),
    sealed BLOB NOT NULL CHECK(length(sealed) BETWEEN 1 AND 134217728)
) STRICT;
CREATE TABLE outbox (
    position INTEGER PRIMARY KEY,
    op TEXT NOT NULL UNIQUE,
    event BLOB NOT NULL CHECK(length(event) BETWEEN 1 AND 524288)
) STRICT;
UPDATE metadata SET reader=2,writer=2 WHERE id=1;
PRAGMA user_version = 2;
