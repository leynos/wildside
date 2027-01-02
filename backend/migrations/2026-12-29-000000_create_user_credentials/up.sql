-- Reserve the sole privileged login. No pre-existing profile is promoted.
CREATE TABLE user_credentials (
    username TEXT PRIMARY KEY CHECK (username = 'admin'),
    user_id UUID NOT NULL UNIQUE REFERENCES users(id) ON DELETE RESTRICT,
    password_hash TEXT NOT NULL CHECK (password_hash LIKE '$argon2id$%')
);
