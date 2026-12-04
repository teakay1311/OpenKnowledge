-- Knowledge Desktop V3.0 Canonical Schema (schema_version = 1)
-- Enforces parent/template constraints, immutable revisions, FSRS schedule guards,
-- operation_log idempotency, event_outbox ordering, and safe FTS5 search metadata.

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS db_meta (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    generation_id TEXT NOT NULL,
    schema_version INTEGER NOT NULL CHECK (schema_version >= 1),
    data_revision INTEGER NOT NULL DEFAULT 0 CHECK (data_revision >= 0),
    event_sequence INTEGER NOT NULL DEFAULT 0 CHECK (event_sequence >= 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS folders (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    normalized_name TEXT NOT NULL,
    is_system INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    metadata_rev INTEGER NOT NULL DEFAULT 1,
    deleted_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_folders_active_name
    ON folders(normalized_name) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS topics (
    id TEXT PRIMARY KEY,
    folder_id TEXT NOT NULL REFERENCES folders(id) ON DELETE RESTRICT,
    title TEXT NOT NULL CHECK (length(trim(title)) > 0),
    normalized_name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL CHECK (kind IN ('structured', 'standalone_practice')),
    metadata_rev INTEGER NOT NULL DEFAULT 1,
    deleted_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_topics_active_folder_name
    ON topics(folder_id, normalized_name) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_topics_active_updated
    ON topics(deleted_at, updated_at DESC);

CREATE TABLE IF NOT EXISTS topic_access (
    topic_id TEXT PRIMARY KEY REFERENCES topics(id) ON DELETE CASCADE,
    last_access_at INTEGER NOT NULL,
    interaction_seq INTEGER NOT NULL,
    context TEXT NOT NULL DEFAULT 'library'
);
CREATE INDEX IF NOT EXISTS idx_topic_access_recent
    ON topic_access(last_access_at DESC, interaction_seq DESC, topic_id ASC);

-- Immutable content-addressed source blobs
CREATE TABLE IF NOT EXISTS source_blobs (
    sha256 TEXT PRIMARY KEY CHECK (length(sha256) = 64),
    relative_path TEXT NOT NULL,
    byte_length INTEGER NOT NULL CHECK (byte_length >= 0),
    state TEXT NOT NULL CHECK (state IN ('staged', 'ready', 'gc_pending')),
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS document_versions (
    id TEXT PRIMARY KEY,
    blob_sha256 TEXT REFERENCES source_blobs(sha256) ON DELETE SET NULL,
    filename TEXT NOT NULL,
    format TEXT NOT NULL CHECK (format IN ('pdf', 'docx', 'markdown', 'text', 'json')),
    byte_length INTEGER NOT NULL CHECK (byte_length >= 0),
    page_count INTEGER,
    is_missing INTEGER NOT NULL DEFAULT 0 CHECK (is_missing IN (0, 1)),
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS topic_documents (
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    source_version_id TEXT NOT NULL REFERENCES document_versions(id) ON DELETE RESTRICT,
    linked_at INTEGER NOT NULL,
    detached_at INTEGER,
    PRIMARY KEY (topic_id, source_version_id)
);

CREATE TABLE IF NOT EXISTS source_references (
    id TEXT PRIMARY KEY,
    source_version_id TEXT NOT NULL REFERENCES document_versions(id) ON DELETE RESTRICT,
    locator_json TEXT NOT NULL CHECK (length(trim(locator_json)) > 2),
    quote TEXT,
    availability TEXT NOT NULL DEFAULT 'available' CHECK (availability IN ('available', 'missing')),
    reason TEXT,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_source_refs_version ON source_references(source_version_id);

-- Unified canonical knowledge graph (Spec A §5, D §15)
CREATE TABLE IF NOT EXISTS entities (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    parent_id TEXT REFERENCES entities(id) ON DELETE RESTRICT,
    kind TEXT NOT NULL CHECK (kind IN (
        'chapter', 'lesson', 'summary', 'slide', 'ku', 'flashcard', 'question', 'game_content'
    )),
    template_id TEXT CHECK (
        (kind = 'slide' AND template_id IN ('S-T01','S-T02','S-T03','S-T04','S-T05','S-T06','S-T07','S-T08')) OR
        (kind = 'summary' AND (template_id IS NULL OR template_id = 'S-T08')) OR
        (kind = 'flashcard' AND template_id IN ('F-T01','F-T02','F-T03')) OR
        (kind = 'question' AND template_id IN ('Q-T01','Q-T02','Q-T03','Q-T04')) OR
        (kind = 'game_content' AND template_id IN ('G-T01','G-T02','G-T03','G-T04')) OR
        (kind IN ('chapter', 'lesson', 'ku') AND template_id IS NULL)
    ),
    sort_order INTEGER NOT NULL DEFAULT 0,
    current_revision_id TEXT,
    recall_revision_id TEXT,
    status TEXT NOT NULL DEFAULT 'valid' CHECK (status IN ('valid', 'quarantined', 'invalid', 'suspended')),
    origin TEXT NOT NULL DEFAULT 'source' CHECK (origin IN ('source', 'user', 'imported')),
    required INTEGER NOT NULL DEFAULT 1 CHECK (required IN (0, 1)),
    deleted_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK (
        (kind = 'chapter' AND parent_id IS NULL) OR
        (kind IN ('lesson', 'summary', 'slide') AND parent_id IS NOT NULL) OR
        (kind IN ('ku', 'flashcard', 'question', 'game_content'))
    )
);
CREATE INDEX IF NOT EXISTS idx_entities_topic_kind ON entities(topic_id, kind, deleted_at);
CREATE INDEX IF NOT EXISTS idx_entities_parent_order ON entities(parent_id, sort_order) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS content_revisions (
    id TEXT PRIMARY KEY,
    entity_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    base_revision_id TEXT REFERENCES content_revisions(id) ON DELETE RESTRICT,
    origin TEXT NOT NULL CHECK (origin IN ('source', 'user', 'imported')),
    revision_class TEXT NOT NULL DEFAULT 'semantic' CHECK (revision_class IN ('metadata', 'cosmetic', 'semantic', 'structural')),
    title TEXT NOT NULL DEFAULT '',
    payload_json TEXT NOT NULL CHECK (length(trim(payload_json)) > 2 AND substr(trim(payload_json), 1, 1) = '{'),
    payload_hash TEXT NOT NULL,
    semantic_hash TEXT NOT NULL,
    source_ref_ids_json TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_revisions_entity ON content_revisions(entity_id, created_at DESC);

-- Prevent mutating immutable content_revisions rows
CREATE TRIGGER IF NOT EXISTS trg_content_revisions_immutable
BEFORE UPDATE ON content_revisions
BEGIN
    SELECT RAISE(ABORT, 'content_revisions rows are immutable');
END;

CREATE TABLE IF NOT EXISTS content_dependencies (
    owner_revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE CASCADE,
    target_entity_id TEXT NOT NULL REFERENCES entities(id) ON DELETE RESTRICT,
    target_revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE RESTRICT,
    dep_kind TEXT NOT NULL CHECK (dep_kind IN ('ku', 'linked_item', 'summary_point')),
    PRIMARY KEY (owner_revision_id, target_entity_id, dep_kind)
);
CREATE INDEX IF NOT EXISTS idx_deps_target ON content_dependencies(target_entity_id, target_revision_id);

CREATE TABLE IF NOT EXISTS content_drafts (
    id TEXT PRIMARY KEY,
    entity_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    base_revision_id TEXT REFERENCES content_revisions(id) ON DELETE SET NULL,
    payload_json TEXT NOT NULL,
    source_ref_ids_json TEXT NOT NULL DEFAULT '[]',
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_drafts_entity ON content_drafts(entity_id);

CREATE TABLE IF NOT EXISTS coverage_ledger (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    source_version_id TEXT NOT NULL REFERENCES document_versions(id) ON DELETE RESTRICT,
    block_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('represented', 'source_reading', 'duplicate', 'non_learning', 'unresolved', 'pending')),
    entity_ids_json TEXT NOT NULL DEFAULT '[]',
    canonical_block_id TEXT,
    reason TEXT,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_coverage_topic ON coverage_ledger(topic_id, status);

CREATE TABLE IF NOT EXISTS review_issues (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    target_entity_id TEXT REFERENCES entities(id) ON DELETE CASCADE,
    target_revision_id TEXT REFERENCES content_revisions(id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('lesson', 'qa', 'flashcard', 'game', 'source', 'proposal')),
    reason_code TEXT NOT NULL,
    title TEXT NOT NULL,
    detail TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved', 'dismissed')),
    old_payload_json TEXT,
    proposed_payload_json TEXT,
    proposal_dependencies_json TEXT,
    source_label TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_issues_topic_state ON review_issues(topic_id, state);

-- Learning progress & credits
CREATE TABLE IF NOT EXISTS lesson_progress (
    lesson_id TEXT PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    chapter_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    completed_revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE RESTRICT,
    seen_slide_ids_json TEXT NOT NULL DEFAULT '[]',
    completed_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS chapter_progress (
    chapter_id TEXT PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    summary_revision_id TEXT REFERENCES content_revisions(id) ON DELETE RESTRICT,
    summary_completed_at INTEGER,
    ever_read_complete INTEGER NOT NULL DEFAULT 0 CHECK (ever_read_complete IN (0, 1)),
    last_read_complete_at INTEGER,
    compatible_ku_revisions_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS practice_credits (
    id TEXT PRIMARY KEY,
    topic_id TEXT NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
    chapter_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK (mode IN ('flashcard', 'qa', 'game')),
    session_id TEXT NOT NULL,
    mode_coverage_revision TEXT NOT NULL,
    revoked_at INTEGER,
    granted_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_credits_chapter_mode ON practice_credits(chapter_id, mode, revoked_at);

-- Sessions & attempts
CREATE TABLE IF NOT EXISTS learning_sessions (
    id TEXT PRIMARY KEY,
    session_key TEXT NOT NULL,
    scope_kind TEXT NOT NULL CHECK (scope_kind IN ('chapter', 'topic', 'topic_review', 'global', 'standalone', 'retry')),
    topic_id TEXT REFERENCES topics(id) ON DELETE CASCADE,
    chapter_id TEXT REFERENCES entities(id) ON DELETE CASCADE,
    mode TEXT NOT NULL CHECK (mode IN ('slide', 'summary', 'flashcard', 'qa', 'game')),
    submode TEXT NOT NULL DEFAULT 'default',
    game_type TEXT,
    status TEXT NOT NULL CHECK (status IN ('active', 'paused', 'completed_full', 'completed_partial', 'invalidated', 'archived')),
    session_version INTEGER NOT NULL DEFAULT 1,
    lease_id TEXT,
    cursor_index INTEGER NOT NULL DEFAULT 0,
    planned_count INTEGER NOT NULL DEFAULT 0,
    active_duration_ms INTEGER NOT NULL DEFAULT 0,
    seed INTEGER NOT NULL DEFAULT 0,
    config_json TEXT NOT NULL DEFAULT '{}',
    ui_state_json TEXT NOT NULL DEFAULT '{}',
    result_snapshot_json TEXT,
    started_at INTEGER NOT NULL,
    last_interaction_at INTEGER NOT NULL,
    interaction_seq INTEGER NOT NULL DEFAULT 0,
    finished_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_sessions_key_status ON learning_sessions(session_key, status);
CREATE INDEX IF NOT EXISTS idx_sessions_unfinished ON learning_sessions(status, last_interaction_at DESC);

CREATE TABLE IF NOT EXISTS session_items (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES learning_sessions(id) ON DELETE CASCADE,
    ordinal INTEGER NOT NULL,
    entity_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE RESTRICT,
    item_kind TEXT NOT NULL,
    phase TEXT NOT NULL DEFAULT 'ready',
    assisted INTEGER NOT NULL DEFAULT 0 CHECK (assisted IN (0, 1)),
    skip_count INTEGER NOT NULL DEFAULT 0,
    first_revealed_at INTEGER,
    waiting_until INTEGER,
    draft_json TEXT,
    first_outcome TEXT,
    latest_outcome TEXT,
    snapshot_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_session_items_session ON session_items(session_id, ordinal);

-- FSRS 6.6.2 Scheduler (only flashcard entities allowed; no row = New)
CREATE TABLE IF NOT EXISTS flashcard_schedules (
    card_id TEXT PRIMARY KEY REFERENCES entities(id) ON DELETE CASCADE,
    recall_revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE RESTRICT,
    schedule_version INTEGER NOT NULL DEFAULT 1 CHECK (schedule_version >= 1),
    state TEXT NOT NULL CHECK (state IN ('learning', 'review', 'relearning')),
    stability REAL NOT NULL CHECK (stability > 0.0),
    difficulty REAL NOT NULL CHECK (difficulty >= 1.0 AND difficulty <= 10.0),
    due_at INTEGER NOT NULL,
    last_review_at INTEGER NOT NULL,
    reps INTEGER NOT NULL DEFAULT 0,
    lapses INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_schedules_due ON flashcard_schedules(due_at ASC, card_id ASC);

CREATE TRIGGER IF NOT EXISTS trg_schedule_only_flashcard
BEFORE INSERT ON flashcard_schedules
BEGIN
    SELECT CASE
        WHEN (SELECT kind FROM entities WHERE id = NEW.card_id) != 'flashcard'
        THEN RAISE(ABORT, 'flashcard_schedules can only reference flashcard entities')
    END;
END;

CREATE TRIGGER IF NOT EXISTS trg_schedule_version_monotonic
BEFORE UPDATE ON flashcard_schedules
BEGIN
    SELECT CASE
        WHEN NEW.schedule_version <= OLD.schedule_version
        THEN RAISE(ABORT, 'schedule_version must strictly increase')
    END;
END;

CREATE TABLE IF NOT EXISTS review_events (
    id TEXT PRIMARY KEY,
    card_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    session_id TEXT NOT NULL REFERENCES learning_sessions(id) ON DELETE CASCADE,
    occurrence_id TEXT NOT NULL,
    recall_revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE RESTRICT,
    rating INTEGER NOT NULL CHECK (rating IN (1, 2, 3, 4)),
    before_schedule_json TEXT,
    after_schedule_json TEXT NOT NULL,
    before_version INTEGER NOT NULL DEFAULT 0,
    after_version INTEGER NOT NULL,
    scheduler_version TEXT NOT NULL DEFAULT 'fsrs-6.6.2-v1',
    committed_at INTEGER NOT NULL,
    undone_at INTEGER
);
CREATE INDEX IF NOT EXISTS idx_review_events_card ON review_events(card_id, committed_at DESC);
CREATE INDEX IF NOT EXISTS idx_review_events_committed ON review_events(committed_at DESC, undone_at);
CREATE UNIQUE INDEX IF NOT EXISTS idx_review_events_card_session_occ ON review_events(card_id, session_id, occurrence_id) WHERE undone_at IS NULL;

CREATE TABLE IF NOT EXISTS practice_attempts (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES learning_sessions(id) ON DELETE CASCADE,
    item_id TEXT NOT NULL REFERENCES session_items(id) ON DELETE CASCADE,
    entity_id TEXT NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
    revision_id TEXT NOT NULL REFERENCES content_revisions(id) ON DELETE RESTRICT,
    attempt_kind TEXT NOT NULL,
    assisted INTEGER NOT NULL DEFAULT 0 CHECK (assisted IN (0, 1)),
    outcome TEXT NOT NULL,
    payload_json TEXT NOT NULL DEFAULT '{}',
    committed_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_attempts_session ON practice_attempts(session_id, committed_at);

-- Smart Import batches, jobs & CP0-CP8 checkpoints
CREATE TABLE IF NOT EXISTS import_batches (
    id TEXT PRIMARY KEY,
    request_id TEXT NOT NULL,
    target_mode TEXT NOT NULL CHECK (target_mode IN ('separate', 'existing', 'group')),
    target_folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL,
    target_topic_id TEXT REFERENCES topics(id) ON DELETE SET NULL,
    group_title TEXT,
    duplicate_batch_decision TEXT,
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS import_jobs (
    id TEXT PRIMARY KEY,
    batch_id TEXT NOT NULL REFERENCES import_batches(id) ON DELETE CASCADE,
    source_display_name TEXT NOT NULL,
    source_format TEXT NOT NULL,
    staged_blob_sha256 TEXT REFERENCES source_blobs(sha256) ON DELETE SET NULL,
    stage TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN (
        'queued', 'preparing', 'waiting_duplicate', 'waiting_password', 'waiting_resource',
        'extracting', 'ocr', 'analyzing', 'validating', 'committing',
        'completed', 'partial', 'failed', 'cancelling', 'cancelled', 'interrupted', 'skipped'
    )),
    job_version INTEGER NOT NULL DEFAULT 1,
    attempt INTEGER NOT NULL DEFAULT 1,
    completed_units INTEGER NOT NULL DEFAULT 0,
    total_units INTEGER,
    unit_kind TEXT NOT NULL DEFAULT 'items',
    policy_hash TEXT NOT NULL DEFAULT '',
    base_topic_revision INTEGER,
    published_topic_ids_json TEXT NOT NULL DEFAULT '[]',
    issue_ids_json TEXT NOT NULL DEFAULT '[]',
    error_code TEXT,
    error_message TEXT,
    hidden_receipt INTEGER NOT NULL DEFAULT 0 CHECK (hidden_receipt IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_import_jobs_state ON import_jobs(state, created_at ASC);

CREATE TABLE IF NOT EXISTS import_checkpoints (
    job_id TEXT NOT NULL REFERENCES import_jobs(id) ON DELETE CASCADE,
    cp_index INTEGER NOT NULL CHECK (cp_index BETWEEN 0 AND 8),
    payload_path TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL,
    source_hash TEXT NOT NULL,
    policy_hash TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (job_id, cp_index)
);

-- Settings, Notifications, AI Models & Backups
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    field_rev INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS notification_outbox (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('daily_review', 'task_completion')),
    local_day TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('reserved', 'delivered', 'deferred', 'discarded')),
    created_at INTEGER NOT NULL,
    delivered_at INTEGER
);

CREATE TABLE IF NOT EXISTS model_installations (
    model_id TEXT PRIMARY KEY,
    manifest_revision TEXT NOT NULL,
    expected_sha256 TEXT NOT NULL,
    expected_bytes INTEGER NOT NULL,
    transfer_state TEXT NOT NULL DEFAULT 'absent',
    integrity_state TEXT NOT NULL DEFAULT 'unchecked',
    installation_state TEXT NOT NULL DEFAULT 'absent',
    compatibility_state TEXT NOT NULL DEFAULT 'unknown',
    durable_bytes INTEGER NOT NULL DEFAULT 0,
    etag TEXT,
    last_error TEXT,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS backup_receipts (
    backup_id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN ('manual', 'auto', 'safety')),
    archive_path TEXT NOT NULL,
    archive_sha256 TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    includes_models INTEGER NOT NULL DEFAULT 0,
    knowledge_count INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

-- Operation log for global (generation_id, request_id) idempotency
CREATE TABLE IF NOT EXISTS operation_log (
    generation_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command TEXT NOT NULL,
    payload_hash TEXT NOT NULL,
    response_json TEXT NOT NULL,
    data_revision INTEGER NOT NULL,
    sequence INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (generation_id, request_id)
);

-- Post-commit Event Outbox
CREATE TABLE IF NOT EXISTS event_outbox (
    sequence INTEGER PRIMARY KEY,
    event_id TEXT NOT NULL UNIQUE,
    event_type TEXT NOT NULL,
    generation_id TEXT NOT NULL,
    data_revision INTEGER NOT NULL,
    payload_json TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

-- Safe FTS5 search index (NEVER stores hidden/locked answers!)
CREATE VIRTUAL TABLE IF NOT EXISTS search_fts USING fts5(
    entity_id UNINDEXED,
    topic_id UNINDEXED,
    group_kind UNINDEXED,
    title_raw,
    title_norm,
    subtitle_raw,
    body_norm,
    tokenize = 'unicode61'
);

CREATE INDEX IF NOT EXISTS idx_practice_attempts_entity_committed ON practice_attempts(entity_id, committed_at DESC);
CREATE INDEX IF NOT EXISTS idx_session_items_entity ON session_items(entity_id);
CREATE INDEX IF NOT EXISTS idx_document_versions_blob ON document_versions(blob_sha256);
CREATE INDEX IF NOT EXISTS idx_review_events_session_committed ON review_events(session_id, committed_at DESC);

CREATE INDEX IF NOT EXISTS idx_topic_documents_source ON topic_documents(source_version_id, detached_at);
CREATE INDEX IF NOT EXISTS idx_import_jobs_staged_blob ON import_jobs(staged_blob_sha256);
