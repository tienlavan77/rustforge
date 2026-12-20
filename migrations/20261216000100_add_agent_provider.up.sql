ALTER TABLE agents
    ADD COLUMN provider VARCHAR(32) NOT NULL DEFAULT 'anthropic'
    AFTER enabled,
    ADD CONSTRAINT chk_agents_provider
        CHECK (provider IN ('anthropic', 'openai'));
