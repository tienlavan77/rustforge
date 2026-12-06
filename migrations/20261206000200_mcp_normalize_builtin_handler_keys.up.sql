-- Normalize legacy debug enum handler values to the persisted allowlist keys.
-- Chuẩn hóa handler enum legacy thành key allowlist được lưu bền vững.
UPDATE mcp_tools
SET handler_key = CASE handler
    WHEN 'SkillsDiscover' THEN 'skills_discover'
    WHEN 'SkillsLoad' THEN 'skills_load'
    WHEN 'SkillsDiscoverAndLoad' THEN 'skills_discover_and_load'
    ELSE handler_key
END
WHERE handler IN ('SkillsDiscover', 'SkillsLoad', 'SkillsDiscoverAndLoad');
