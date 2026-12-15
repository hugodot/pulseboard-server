-- Signing in to /admin. A person gives the admin token once and gets a
-- cookie; this is the server's side of that cookie. Only a hash of the
-- cookie's value is kept, next to a hash of the admin token it was made
-- under, so changing the token ends every session.
CREATE TABLE admin_sessions (
    session_hash TEXT PRIMARY KEY,
    token_hash   TEXT NOT NULL,
    created_at   TEXT NOT NULL,
    expires_at   TEXT NOT NULL
);
