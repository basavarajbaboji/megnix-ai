use anyhow::Result;
use megnix_sync::sync_engine::SyncEngine;
use rusqlite::Connection;

#[test]
fn test_sync_replication_flow() -> Result<()> {
    let conn = Connection::open_in_memory()?;
    SyncEngine::initialize_db(&conn)?;

    SyncEngine::append_event(&conn, "evt-1", "chat_message", "{\"session_id\": \"s-1\", \"role\": \"user\", \"content\": \"hello\"}")?;
    SyncEngine::append_event(&conn, "evt-2", "chat_message", "{\"session_id\": \"s-1\", \"role\": \"assistant\", \"content\": \"hi\"}")?;

    let unreplicated = SyncEngine::get_unreplicated_events(&conn)?;
    assert_eq!(unreplicated.len(), 2);
    assert_eq!(unreplicated[0].1, "evt-1");
    assert_eq!(unreplicated[1].1, "evt-2");

    let replica_conn = Connection::open_in_memory()?;
    SyncEngine::initialize_db(&replica_conn)?;

    for ev in &unreplicated {
        SyncEngine::apply_replicated_event(&replica_conn, &ev.2, &ev.3)?;
        SyncEngine::mark_replicated(&conn, ev.0)?;
    }

    let unreplicated_now = SyncEngine::get_unreplicated_events(&conn)?;
    assert_eq!(unreplicated_now.len(), 0);

    let count: i64 = replica_conn.query_row(
        "SELECT COUNT(*) FROM messages WHERE session_id = 's-1'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(count, 2);

    Ok(())
}
