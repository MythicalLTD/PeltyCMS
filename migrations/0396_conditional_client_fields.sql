-- Conditional client custom fields (WHMCS Conditional Fields Lite-style).
-- Empty country/value lists and NULL peer-field ids mean "no gate" for that
-- axis. Show and require rules are independent; both axes AND together.
ALTER TABLE client_fields
    ADD COLUMN show_countries TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN show_field_id UUID REFERENCES client_fields(id) ON DELETE SET NULL,
    ADD COLUMN show_field_values TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN require_countries TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN require_field_id UUID REFERENCES client_fields(id) ON DELETE SET NULL,
    ADD COLUMN require_field_values TEXT[] NOT NULL DEFAULT '{}';

ALTER TABLE client_fields
    ADD CONSTRAINT client_fields_show_field_not_self
        CHECK (show_field_id IS NULL OR show_field_id <> id),
    ADD CONSTRAINT client_fields_require_field_not_self
        CHECK (require_field_id IS NULL OR require_field_id <> id);
