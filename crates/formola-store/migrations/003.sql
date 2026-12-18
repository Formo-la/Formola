-- Separate persisted capacity from transfer and working-set limits.
DROP TRIGGER count_new;
DROP TRIGGER count_changed;
DROP TRIGGER count_removed;
ALTER TABLE metadata RENAME TO prior;
CREATE TABLE metadata (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    workspace TEXT NOT NULL,
    incarnation TEXT NOT NULL,
    person TEXT NOT NULL,
    device TEXT NOT NULL,
    anchor BLOB NOT NULL,
    reader INTEGER NOT NULL,
    writer INTEGER NOT NULL,
    head INTEGER NOT NULL CHECK (head >= 0),
    generation INTEGER NOT NULL CHECK (generation >= 0),
    records INTEGER NOT NULL DEFAULT 0 CHECK (records BETWEEN 0 AND 2000000),
    bytes INTEGER NOT NULL DEFAULT 0 CHECK (bytes BETWEEN 0 AND 1073741824),
    objects BLOB NOT NULL
) STRICT;
INSERT INTO metadata SELECT * FROM prior;
DROP TABLE prior;
UPDATE metadata SET reader=3, writer=3;
CREATE TRIGGER count_new AFTER INSERT ON records BEGIN
    UPDATE metadata SET records = records+1, bytes = bytes+length(NEW.payload) WHERE id = 1;
END;
CREATE TRIGGER count_removed AFTER DELETE ON records BEGIN
    UPDATE metadata SET records = records-1, bytes = bytes-length(OLD.payload) WHERE id = 1;
END;
CREATE TRIGGER count_changed AFTER UPDATE OF payload ON records BEGIN
    UPDATE metadata SET bytes = bytes + length(NEW.payload) - length(OLD.payload) WHERE id = 1;
END;

-- Rebuild under the exclusive lease from checked records on migration.
ALTER TABLE issues ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE issues ADD COLUMN terms INTEGER NOT NULL DEFAULT 0;
CREATE INDEX issue_recent ON issues(live,seq DESC,id);
CREATE INDEX issue_number ON issues(live,substr(human_key,1,instr(human_key,'-')-1),cast(substr(human_key,instr(human_key,'-')+1) as integer),id);
CREATE INDEX issue_history ON records(json_extract(CAST(payload AS TEXT),'$.issue'),id DESC) WHERE kind='history';
CREATE INDEX issue_comments ON records(json_extract(CAST(payload AS TEXT),'$.issue')) WHERE kind='comment';
CREATE INDEX tombstones ON records(CASE WHEN json_valid(CAST(payload AS TEXT)) THEN json_extract(CAST(payload AS TEXT),'$.deleted_at') END)
WHERE kind IN ('comment','issue') AND CASE WHEN json_valid(CAST(payload AS TEXT)) THEN json_extract(CAST(payload AS TEXT),'$.deleted_at') END IS NOT NULL;

-- Fail closed on out-of-band DML. A domain write clears this in that same
-- transaction only after updating both authority and derived rows.
CREATE TABLE consistency(id INTEGER PRIMARY KEY CHECK(id=1),dirty INTEGER NOT NULL) STRICT;
INSERT INTO consistency VALUES(1,0);
CREATE TRIGGER mark_issues_insert AFTER INSERT ON issues
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_issues_delete AFTER DELETE ON issues
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_issues_update AFTER UPDATE ON issues
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_labels_insert AFTER INSERT ON labels
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_labels_delete AFTER DELETE ON labels
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_labels_update AFTER UPDATE ON labels
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_totals_insert AFTER INSERT ON totals
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_totals_delete AFTER DELETE ON totals
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_totals_update AFTER UPDATE ON totals
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_records_insert AFTER INSERT ON records
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_records_delete AFTER DELETE ON records
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_records_update AFTER UPDATE ON records
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_metadata_insert AFTER INSERT ON metadata
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_metadata_delete AFTER DELETE ON metadata
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
CREATE TRIGGER mark_metadata_update AFTER UPDATE ON metadata
WHEN (SELECT dirty FROM consistency WHERE id=1)=0 BEGIN
    UPDATE consistency SET dirty=1 WHERE id=1;
END;
-- A damaged queue, grant ledger or enrollment cannot be reconstructed
-- by rebuilding derived projections. Reserve dirty=2 for these tables.
CREATE TRIGGER mark_outbox_insert AFTER INSERT ON outbox
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_outbox_update AFTER UPDATE ON outbox
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_outbox_delete AFTER DELETE ON outbox
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_delegations_insert AFTER INSERT ON delegations
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_delegations_update AFTER UPDATE ON delegations
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_delegations_delete AFTER DELETE ON delegations
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_sync_record_insert AFTER INSERT ON sync_record
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_sync_record_update AFTER UPDATE ON sync_record
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
CREATE TRIGGER mark_sync_record_delete AFTER DELETE ON sync_record
BEGIN
    UPDATE consistency SET dirty=2 WHERE id=1;
END;
PRAGMA user_version=3;
