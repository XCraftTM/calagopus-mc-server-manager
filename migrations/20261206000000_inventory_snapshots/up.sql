CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_inventory_snapshots" (
    "uuid" uuid PRIMARY KEY NOT NULL,
    "server_uuid" uuid NOT NULL REFERENCES "servers" ("uuid") ON DELETE CASCADE,
    "player_uuid" uuid NOT NULL,
    -- the panel user whose change followed the snapshot
    "user_uuid" uuid REFERENCES "users" ("uuid") ON DELETE SET NULL,
    "user_name" varchar(255) NOT NULL,
    -- what followed: "inventory" (an edit), "kill" or "restore"
    "reason" varchar(32) NOT NULL,
    -- where the items were read: "live" (the helper) or "saved" (the player file)
    "source" varchar(16) NOT NULL,
    -- JSON: [{"slot": "inv:0", "snbt": "{id:\"minecraft:stone\",count:1}"}, …]
    "items" text NOT NULL,
    "created" timestamp NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS "dev_xcrafttm_mcmanager_inventory_snapshots_player_idx"
    ON "dev_xcrafttm_mcmanager_inventory_snapshots" ("server_uuid", "player_uuid", "created");
