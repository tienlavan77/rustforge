# MCP Phase 3 Release Runbook

## Contract

- `POST /api/mcp/sessions` creates an authenticated session.
- `POST /api/mcp/sessions/{id}/messages` carries JSON-RPC 2.0.
- `GET /api/mcp/sessions/{id}/events` is SSE with keep-alive and no replay.
- `DELETE /api/mcp/sessions/{id}` closes an owned session.
- `Last-Event-ID` or `last_event_id` produces `refresh_required`; old events are never replayed.
- `project_id` is bound at session creation and cannot be overridden by tool arguments.
- `project_id = null` is global-only; project sessions see project plus global skills.
- Limits: 1 MiB body, 16 KiB aggregate headers, 256 sessions, 64 events, 8 in-flight calls, 30-minute idle, 30-second request timeout.

## Deployment

Provide `DATABASE_URL`, `AUTH_JWT_SECRET` (at least 32 bytes), `AUTH_JWT_ISSUER`, `AUTH_JWT_AUDIENCE`, bind host/port, database and worker pool limits. Configure `FORGERUST_GLOBAL_SKILLS_ROOT` only for an approved global skill root. TLS termination and trusted proxy identity are deployment responsibilities; expose MCP only behind the authenticated network boundary.

Probe `/healthz` for liveness and `/readyz` for database readiness. During graceful shutdown readiness becomes `draining`, new MCP work returns `503 server_draining`, and existing SSE connections are allowed to close under the server timeout.

## Security and rollback

Authorization headers, JWTs, database credentials, absolute paths, skill content, SQL and internal handles must never be logged. The operator side-channel is test-only and ignored when `APP_ENV=production`. Registry mutation remains a trusted control-plane operation and is not available to agent tools. To disable MCP, stop routing `/api/mcp/*`, drain the server, and restart with the previous release; do not alter project roots or persisted skill rows as part of rollback.
