-- Texture packs: a user's own (user_uuid set) or panel defaults chosen by admins (user_uuid NULL).
CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_texture_packs" (
    "uuid" uuid PRIMARY KEY NOT NULL,
    "user_uuid" uuid REFERENCES "users" ("uuid") ON DELETE CASCADE,
    "name" varchar(255) NOT NULL,
    "description" text NOT NULL DEFAULT '',
    "sha256" char(64) NOT NULL,
    "size" bigint NOT NULL,
    "has_icon" boolean NOT NULL DEFAULT false,
    "enabled" boolean NOT NULL DEFAULT true,
    "position" integer NOT NULL DEFAULT 0,
    "created" timestamp NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS "dev_xcrafttm_mcmanager_texture_packs_user_idx"
    ON "dev_xcrafttm_mcmanager_texture_packs" ("user_uuid");

-- Pack files, content-addressed and split into chunks (the extension's cache directory may be temporary).
CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_texture_pack_chunks" (
    "sha256" char(64) NOT NULL,
    "idx" integer NOT NULL,
    "data" bytea NOT NULL,
    PRIMARY KEY ("sha256", "idx")
);

-- Per user: whether the panel defaults apply, and which of them are switched off.
CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_texture_pack_prefs" (
    "user_uuid" uuid PRIMARY KEY NOT NULL REFERENCES "users" ("uuid") ON DELETE CASCADE,
    "use_defaults" boolean NOT NULL DEFAULT true,
    "disabled_defaults" uuid[] NOT NULL DEFAULT '{}'
);
