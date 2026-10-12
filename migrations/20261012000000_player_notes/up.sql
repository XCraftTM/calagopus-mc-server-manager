CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_player_notes" (
    "uuid" uuid PRIMARY KEY NOT NULL,
    "server_uuid" uuid NOT NULL REFERENCES "servers" ("uuid") ON DELETE CASCADE,
    "player_uuid" uuid NOT NULL,
    "author_uuid" uuid REFERENCES "users" ("uuid") ON DELETE SET NULL,
    "author_name" varchar(255) NOT NULL,
    "content" text NOT NULL,
    "created" timestamp NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS "dev_xcrafttm_mcmanager_player_notes_server_player_idx"
    ON "dev_xcrafttm_mcmanager_player_notes" ("server_uuid", "player_uuid");
