ALTER TABLE agents
    DROP CONSTRAINT chk_agents_provider,
    DROP COLUMN provider;
