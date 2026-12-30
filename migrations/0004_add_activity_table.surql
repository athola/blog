-- Activity: notes, announcements of posts, and what is synced from GitHub and X.
-- The server writes as a system user, which permissions do not apply to.
DEFINE TABLE OVERWRITE activity TYPE NORMAL SCHEMAFULL
    PERMISSIONS
        FOR select FULL
        FOR create, update, delete NONE;

DEFINE FIELD OVERWRITE content ON activity TYPE string ASSERT $value != NONE;
DEFINE FIELD OVERWRITE tags ON activity TYPE array<string>;
DEFINE FIELD OVERWRITE source ON activity TYPE option<string>;
DEFINE FIELD OVERWRITE created_at ON activity TYPE datetime DEFAULT time::now();

-- The repository that `source` is in, as https://github.com/owner/name in lower
-- case, so that a project's activity can be looked up by index.
DEFINE FIELD OVERWRITE repository ON activity TYPE option<string> VALUE {
    LET $address = string::replace(string::lowercase(source ?? ""), <regex> "[?#].*$", "");
    LET $parts = string::split($address, "/");
    RETURN IF array::slice($parts, 0, 3) = ["https:", "", "github.com"] AND $parts[4]
        THEN array::join(array::slice($parts, 0, 5), "/")
        ELSE NONE
        END;
};
-- Computes it for activities from before the field existed.
UPDATE activity WHERE repository = NONE
    AND string::starts_with(source ?? "", "https://github.com/");

DEFINE INDEX OVERWRITE idx_activity_created_at ON activity COLUMNS created_at;
DEFINE INDEX OVERWRITE idx_activity_repository ON activity COLUMNS repository, created_at;
DEFINE INDEX OVERWRITE idx_activity_source ON activity COLUMNS source;
