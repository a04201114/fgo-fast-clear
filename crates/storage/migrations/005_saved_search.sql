CREATE TABLE saved_search (
    box_revision INTEGER NOT NULL REFERENCES player_snapshots(revision),
    quest INTEGER NOT NULL, phase INTEGER NOT NULL, data BLOB NOT NULL,
    PRIMARY KEY(box_revision, quest, phase)
);
