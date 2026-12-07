-- Staff-pinned featured KB articles for the client knowledgebase home
-- (WHMCS-style "popular / highlighted" strip) and empty-search suggestions.
ALTER TABLE kb_articles
    ADD COLUMN is_featured BOOLEAN NOT NULL DEFAULT false;

CREATE INDEX kb_articles_featured_idx
    ON kb_articles (views DESC, title)
    WHERE is_featured AND is_published;
