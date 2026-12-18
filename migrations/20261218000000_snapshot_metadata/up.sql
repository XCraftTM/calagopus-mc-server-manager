-- Store slot count and Minecraft data version alongside each inventory snapshot so listing
-- snapshots does not need to load multi-megabyte item blobs and old snapshots decode with their
-- original text/item format.
ALTER TABLE "dev_xcrafttm_mcmanager_inventory_snapshots"
    ADD COLUMN IF NOT EXISTS "item_count" integer,
    ADD COLUMN IF NOT EXISTS "data_version" integer;

UPDATE "dev_xcrafttm_mcmanager_inventory_snapshots"
SET "item_count" = json_array_length("items"::json)
WHERE "item_count" IS NULL;
