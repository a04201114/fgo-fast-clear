CREATE TABLE public_data (
    region TEXT NOT NULL, hash TEXT NOT NULL, stamp INTEGER NOT NULL, data BLOB NOT NULL,
    PRIMARY KEY(region, hash, stamp)
);
CREATE TABLE public_head (
    region TEXT PRIMARY KEY, hash TEXT NOT NULL, stamp INTEGER NOT NULL,
    FOREIGN KEY(region,hash,stamp) REFERENCES public_data(region,hash,stamp)
);
CREATE TABLE player_snapshots (
    revision INTEGER PRIMARY KEY, region TEXT NOT NULL, profile TEXT NOT NULL, data BLOB NOT NULL
);
CREATE INDEX player_history ON player_snapshots(region,profile,revision DESC);
