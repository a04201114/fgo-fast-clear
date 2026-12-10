-- The original public JSON projection did not retain servant ascension level caps.
ALTER TABLE public_data ADD COLUMN projection INTEGER NOT NULL DEFAULT 1;
