-- Per-server settings of the extension: overrides for the detected software and Minecraft version,
-- and the CurseForge API key (encrypted with the panel's key).
CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_server_settings" (
    "server_uuid" uuid PRIMARY KEY NOT NULL REFERENCES "servers" ("uuid") ON DELETE CASCADE,
    "software" varchar(64),
    "minecraft_version" varchar(64),
    "curseforge_key" bytea,
    "updated" timestamp NOT NULL DEFAULT now()
);

-- Where installed files came from when the file itself can't tell (SpigotMC has no hash lookup),
-- keyed by the file's SHA-256.
CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_content_sources" (
    "server_uuid" uuid NOT NULL REFERENCES "servers" ("uuid") ON DELETE CASCADE,
    "sha256" char(64) NOT NULL,
    "store" varchar(32) NOT NULL,
    "project_id" varchar(128) NOT NULL,
    "version_id" varchar(128),
    "version_name" varchar(255),
    "created" timestamp NOT NULL DEFAULT now(),
    PRIMARY KEY ("server_uuid", "sha256")
);
