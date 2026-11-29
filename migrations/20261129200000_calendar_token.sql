-- SHA-256 of the secret in an admin's private calendar feed URL. Calendar apps
-- can't log in, so the URL itself is the credential. Generating a new one
-- replaces this, which revokes the old URL.
ALTER TABLE users ADD COLUMN calendar_token_hash BYTEA UNIQUE;
