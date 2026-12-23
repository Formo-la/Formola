-- Native schema generation one. Local wire and export versions are independent.
PRAGMA application_id = 1179603533;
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
    bytes INTEGER NOT NULL DEFAULT 0 CHECK (bytes BETWEEN 0 AND 268435456),
    objects BLOB NOT NULL
) STRICT;
CREATE TABLE records (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    payload BLOB NOT NULL CHECK (length(payload) BETWEEN 1 AND 4194304),
    checksum BLOB NOT NULL,
    PRIMARY KEY (kind,id)
) STRICT;
CREATE TRIGGER count_new AFTER INSERT ON records BEGIN
    UPDATE metadata SET records = records+1, bytes = bytes+length(NEW.payload) WHERE id = 1;
END;
CREATE TRIGGER count_removed AFTER DELETE ON records BEGIN
    UPDATE metadata SET records = records-1, bytes = bytes-length(OLD.payload) WHERE id = 1;
END;
CREATE TRIGGER count_changed AFTER UPDATE OF payload ON records BEGIN
    UPDATE metadata SET bytes = bytes + length(NEW.payload) - length(OLD.payload) WHERE id = 1;
END;
CREATE TABLE issues (
    id TEXT PRIMARY KEY,
    human_key TEXT UNIQUE NOT NULL,
    seq INTEGER NOT NULL,
    live INTEGER NOT NULL CHECK (live IN (0,1)),
    status TEXT NOT NULL,
    priority TEXT NOT NULL,
    assignee TEXT,
    cycle INTEGER,
    parent TEXT
) STRICT, WITHOUT ROWID;
CREATE INDEX issue_status ON issues(live,status,seq DESC,id);
CREATE INDEX issue_priority ON issues(priority);
CREATE INDEX issue_assignee ON issues(assignee);
CREATE INDEX issue_cycle ON issues(cycle);
CREATE INDEX issue_placement ON issues(parent);
CREATE TABLE labels (
    issue TEXT NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    PRIMARY KEY(issue,label)
) STRICT, WITHOUT ROWID;
CREATE INDEX label_value ON labels(label,issue);
CREATE TABLE totals (
    status TEXT PRIMARY KEY,
    n INTEGER NOT NULL CHECK(n>=0)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER project_new AFTER INSERT ON issues WHEN NEW.live BEGIN
    INSERT INTO totals(status,n) VALUES(NEW.status,1)
    ON CONFLICT(status) DO UPDATE SET n=n+1;
END;
CREATE TRIGGER project_removed AFTER DELETE ON issues WHEN OLD.live BEGIN
    UPDATE totals SET n=n-1 WHERE status=OLD.status;
    DELETE FROM totals WHERE n=0;
END;
PRAGMA user_version = 1;
