-- SEO meta description for knowledge base articles (WHMCS-style).
ALTER TABLE kb_articles
    ADD COLUMN meta_description TEXT NOT NULL DEFAULT ''
        CHECK (char_length(meta_description) <= 300);
