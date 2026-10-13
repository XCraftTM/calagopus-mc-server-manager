-- Where content of each kind is installed, when not the default folder: {"plugin": "plugins", ...}
ALTER TABLE "dev_xcrafttm_mcmanager_server_settings" ADD COLUMN IF NOT EXISTS "folders" text;
