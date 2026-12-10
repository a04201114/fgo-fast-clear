CREATE TABLE animation_overrides (
    region TEXT NOT NULL, servant INTEGER NOT NULL, np INTEGER NOT NULL,
    costume INTEGER NOT NULL CHECK (costume IN (0,1)),
    appearance INTEGER NOT NULL, milliseconds INTEGER NOT NULL CHECK (milliseconds >= 0),
    PRIMARY KEY(region,servant,np,costume,appearance)
);
