-- Optional WHMCS-style linkage: a network issue may reference a provisioning
-- server and/or catalog product so signed-in clients can see "affects you".
ALTER TABLE network_issues
    ADD COLUMN server_id  UUID REFERENCES servers(id) ON DELETE SET NULL,
    ADD COLUMN product_id UUID REFERENCES products(id) ON DELETE SET NULL;

CREATE INDEX network_issues_server ON network_issues (server_id) WHERE server_id IS NOT NULL;
CREATE INDEX network_issues_product ON network_issues (product_id) WHERE product_id IS NOT NULL;
