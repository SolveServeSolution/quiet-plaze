-- Roles on a self-hosted server (docs/design/cloud-teams.md): what a person is in its one workspace, by
-- address (it may be there before they first sign in), and who may open or change each collection.
-- No row: a member; a collection starts open to every member, as those there before were.
ALTER TABLE workspace_members ADD COLUMN role TEXT NOT NULL DEFAULT 'member';  -- admin, member, viewer, suspended
ALTER TABLE libraries ADD COLUMN access TEXT NOT NULL DEFAULT 'edit';          -- everyone else's: edit, view, none
CREATE TABLE IF NOT EXISTS library_access (
  library_id TEXT NOT NULL,
  email TEXT NOT NULL,             -- lower case
  level TEXT NOT NULL,             -- view, edit, manage: it wins over the collection's own
  PRIMARY KEY (library_id, email)
);
CREATE INDEX IF NOT EXISTS library_access_email ON library_access(email);
