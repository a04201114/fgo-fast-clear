CREATE TABLE presets (
    region TEXT NOT NULL, name TEXT NOT NULL, data BLOB NOT NULL,
    PRIMARY KEY(region,name)
);
CREATE TABLE phase_cache (
    region TEXT NOT NULL, hash TEXT NOT NULL, stamp INTEGER NOT NULL, quest INTEGER NOT NULL,
    phase INTEGER NOT NULL, data BLOB NOT NULL,
    PRIMARY KEY(region,hash,stamp,quest,phase),
    FOREIGN KEY(region,hash,stamp) REFERENCES public_data(region,hash,stamp)
);
