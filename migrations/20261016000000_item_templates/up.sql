CREATE TABLE IF NOT EXISTS "dev_xcrafttm_mcmanager_item_templates" (
    "user_uuid" uuid NOT NULL REFERENCES "users" ("uuid") ON DELETE CASCADE,
    "slot" smallint NOT NULL,
    "snbt" text NOT NULL,
    "updated" timestamp NOT NULL DEFAULT now(),
    PRIMARY KEY ("user_uuid", "slot")
);
