-- Department-scoped ticket macro variables (WHMCS-style {{placeholders}}).
-- Built-ins like {{client_name}} / {{service_domain}} are resolved in code;
-- this table stores operator-defined extras offered per department (or globally).
CREATE TABLE ticket_macro_variables (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- NULL: offered in every department. A department row with the same key
    -- overrides the global one when expanding for that department.
    department_id  UUID REFERENCES ticket_departments(id) ON DELETE CASCADE,
    key            TEXT NOT NULL
                   CHECK (key ~ '^[a-z][a-z0-9_]{0,63}$'),
    label          TEXT NOT NULL DEFAULT '' CHECK (length(label) <= 100),
    -- May itself contain built-in placeholders; expanded before insert.
    value          TEXT NOT NULL DEFAULT '' CHECK (length(value) <= 2000),
    is_active      BOOLEAN NOT NULL DEFAULT true,
    sort_order     INT NOT NULL DEFAULT 0,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- One active key per department (or global); NULLS NOT DISTINCT so two
-- global rows with the same key still conflict.
CREATE UNIQUE INDEX ticket_macro_variables_dept_key
    ON ticket_macro_variables (department_id, key) NULLS NOT DISTINCT;

CREATE INDEX ticket_macro_variables_dept
    ON ticket_macro_variables (department_id, sort_order, key);
