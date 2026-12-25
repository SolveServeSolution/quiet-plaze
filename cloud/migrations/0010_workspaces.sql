-- Shared workspaces on a self-hosted server (docs/design/cloud-teams.md): its owner's folders, and who else
-- may open them. Every folder stays u_owner's; a member is an address at the company's Google domain.
-- Empty on Quiet's own service, which has no route to them.
CREATE TABLE IF NOT EXISTS workspaces (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS workspace_members (
  workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  email TEXT NOT NULL,             -- lower case; there before the person first signs in
  added_at INTEGER NOT NULL,
  PRIMARY KEY (workspace_id, email)
);
CREATE INDEX IF NOT EXISTS workspace_members_email ON workspace_members(email);
ALTER TABLE libraries ADD COLUMN workspace_id TEXT;
