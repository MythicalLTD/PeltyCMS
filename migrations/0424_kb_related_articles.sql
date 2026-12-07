-- Manual related-article links for the knowledge base (WHMCS-style).
-- Public article views prefer these; when empty they fall back to shared
-- tags, then same-category published articles.
CREATE TABLE kb_article_related (
    article_id UUID NOT NULL REFERENCES kb_articles(id) ON DELETE CASCADE,
    related_id UUID NOT NULL REFERENCES kb_articles(id) ON DELETE CASCADE,
    sort_order INT NOT NULL DEFAULT 0,
    PRIMARY KEY (article_id, related_id),
    CHECK (article_id <> related_id)
);
CREATE INDEX kb_article_related_related_idx ON kb_article_related (related_id);
