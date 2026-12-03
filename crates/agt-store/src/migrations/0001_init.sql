CREATE TABLE projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  root TEXT NOT NULL UNIQUE,
  default_branch TEXT NOT NULL
) STRICT;

CREATE TABLE tasks (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects (id),
  title TEXT NOT NULL,
  prompt TEXT NOT NULL,
  base TEXT NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
) STRICT;

CREATE INDEX tasks_by_project ON tasks (project_id);

CREATE TABLE attempts (
  id TEXT PRIMARY KEY,
  task_id TEXT NOT NULL REFERENCES tasks (id),
  provider TEXT NOT NULL,
  worktree TEXT NOT NULL,
  branch TEXT NOT NULL,
  session TEXT NOT NULL,
  state TEXT NOT NULL
) STRICT;

CREATE INDEX attempts_by_task ON attempts (task_id);

CREATE TABLE change_log (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  entity TEXT NOT NULL,
  entity_id TEXT NOT NULL,
  op TEXT NOT NULL
) STRICT;

CREATE TRIGGER projects_ai AFTER INSERT ON projects BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('project', NEW.id, 'insert');
END;
CREATE TRIGGER projects_au AFTER UPDATE ON projects BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('project', NEW.id, 'update');
END;
CREATE TRIGGER projects_ad AFTER DELETE ON projects BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('project', OLD.id, 'delete');
END;

CREATE TRIGGER tasks_ai AFTER INSERT ON tasks BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('task', NEW.id, 'insert');
END;
CREATE TRIGGER tasks_au AFTER UPDATE ON tasks BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('task', NEW.id, 'update');
END;
CREATE TRIGGER tasks_ad AFTER DELETE ON tasks BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('task', OLD.id, 'delete');
END;

CREATE TRIGGER attempts_ai AFTER INSERT ON attempts BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('attempt', NEW.id, 'insert');
END;
CREATE TRIGGER attempts_au AFTER UPDATE ON attempts BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('attempt', NEW.id, 'update');
END;
CREATE TRIGGER attempts_ad AFTER DELETE ON attempts BEGIN
  INSERT INTO change_log (entity, entity_id, op) VALUES ('attempt', OLD.id, 'delete');
END;
