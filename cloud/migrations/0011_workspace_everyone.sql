-- A shared workspace everyone who may sign in is in (docs/design/cloud-teams.md), without their address on it.
-- Those there before stay as they were: only who was added.
ALTER TABLE workspaces ADD COLUMN everyone INTEGER NOT NULL DEFAULT 0;
