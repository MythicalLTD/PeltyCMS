-- SSL product certificate expiry reminders + auto-renew claims (MarketConnect parity).
-- Tracks notices/renewals per service per certificate validity date so each fires once.

CREATE TABLE ssl_service_reminders (
    service_id  UUID NOT NULL REFERENCES services(id) ON DELETE CASCADE,
    for_expiry  DATE NOT NULL,
    days_before INT  NOT NULL CHECK (days_before >= 0 AND days_before <= 365),
    sent_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (service_id, for_expiry, days_before)
);

CREATE TABLE ssl_service_renewals (
    service_id  UUID NOT NULL REFERENCES services(id) ON DELETE CASCADE,
    for_expiry  DATE NOT NULL,
    renewed_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    ok          BOOLEAN NOT NULL DEFAULT TRUE,
    error       TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (service_id, for_expiry)
);

CREATE INDEX ssl_service_reminders_sent_idx ON ssl_service_reminders (sent_at);
CREATE INDEX ssl_service_renewals_renewed_idx ON ssl_service_renewals (renewed_at);
