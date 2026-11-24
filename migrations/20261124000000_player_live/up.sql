DROP TABLE IF EXISTS "dev_xcrafttm_mcmanager_player_live";
CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_player_live" (
    "server_uuid" uuid NOT NULL REFERENCES "servers" ("uuid") ON DELETE CASCADE,
    "player_uuid" uuid NOT NULL,
    -- the helper's player object (JSON) without inventories, which the player file keeps
    "data" text NOT NULL,
    -- unix ms the player was last seen online
    "updated" bigint NOT NULL,
    PRIMARY KEY ("server_uuid", "player_uuid")
);
