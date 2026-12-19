-- Opaque encrypted accepted rows and index pages. Only the protected sync
-- adapter interprets a digest or opens a page. No plaintext identifiers.
CREATE TABLE sync_pages(
    digest BLOB PRIMARY KEY CHECK(length(digest)=32),
    sealed BLOB NOT NULL CHECK(length(sealed) BETWEEN 1 AND 8388608)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER mark_sync_pages_insert AFTER INSERT ON sync_pages
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_sync_pages_update AFTER UPDATE ON sync_pages
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_sync_pages_delete AFTER DELETE ON sync_pages
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
-- Keep status and overlay checks independent of the unacknowledged tail.
ALTER TABLE metadata ADD COLUMN pending INTEGER NOT NULL DEFAULT 0 CHECK(pending>=0);
UPDATE metadata SET reader=4,writer=4,pending=(SELECT count(*) FROM outbox) WHERE id=1;
CREATE TRIGGER count_outbox_insert AFTER INSERT ON outbox
BEGIN
    UPDATE metadata SET pending=pending+1 WHERE id=1;
END;
CREATE TRIGGER count_outbox_delete AFTER DELETE ON outbox
BEGIN
    UPDATE metadata SET pending=pending-1 WHERE id=1;
END;
PRAGMA user_version=4;
