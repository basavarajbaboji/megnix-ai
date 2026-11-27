use rusqlite::Connection;

fn main() {
    let db_paths = vec![
        r"c:\assistent_final\assistent-main\megnix.db",
        r"c:\assistent_final\assistent-main\megnix_tools.db",
        r"c:\assistent_final\assistent-main\megnix_ai\megnix.db",
        r"c:\assistent_final\assistent-main\megnix_ai\megnix_tools.db",
    ];

    for path in db_paths {
        if !std::path::Path::new(path).exists() {
            continue;
        }
        println!("==================================================");
        println!("DB FILE: {}", path);
        println!("==================================================");

        if let Ok(conn) = Connection::open(path) {
            if let Ok(mut stmt) = conn.prepare("SELECT name FROM sqlite_master WHERE type='table'")
            {
                let tables: Vec<String> = stmt
                    .query_map([], |row| row.get(0))
                    .unwrap()
                    .filter_map(|r| r.ok())
                    .collect();
                println!("Tables: {:?}", tables);

                for t in &tables {
                    if t == "messages" {
                        println!("\n--- RECENT MESSAGES in {} ---", t);
                        if let Ok(mut msg_stmt) = conn.prepare(&format!("SELECT id, session_id, role, substr(content, 1, 150), created_at FROM {} ORDER BY id DESC LIMIT 15", t)) {
                            let rows = msg_stmt.query_map([], |row| {
                                Ok((
                                    row.get::<_, i64>(0)?,
                                    row.get::<_, String>(1)?,
                                    row.get::<_, String>(2)?,
                                    row.get::<_, String>(3)?,
                                    row.get::<_, String>(4)?,
                                ))
                            });
                            if let Ok(iter) = rows {
                                for r in iter.filter_map(|x| x.ok()) {
                                    println!("  [Msg #{}] Role: {} | Created: {} | Content: {}", r.0, r.2, r.4, r.3.replace('\n', " "));
                                }
                            }
                        }
                    }

                    if t == "agent_execution_ledger" {
                        println!("\n--- RECENT EXECUTION LEDGER ---");
                        if let Ok(mut ledg_stmt) = conn.prepare(&format!("SELECT id, step, action_name, substr(args, 1, 100), status, substr(result_summary, 1, 150) FROM {} ORDER BY id DESC LIMIT 15", t)) {
                            let rows = ledg_stmt.query_map([], |row| {
                                Ok((
                                    row.get::<_, i64>(0)?,
                                    row.get::<_, i64>(1)?,
                                    row.get::<_, String>(2)?,
                                    row.get::<_, String>(3)?,
                                    row.get::<_, String>(4)?,
                                    row.get::<_, String>(5)?,
                                ))
                            });
                            if let Ok(iter) = rows {
                                for r in iter.filter_map(|x| x.ok()) {
                                    println!("  [Step {}] Action: {} | Status: {} | Args: {} | Result: {}", r.1, r.2, r.4, r.3, r.5.replace('\n', " "));
                                }
                            }
                        }
                    }

                    if t == "agent_observations" {
                        println!("\n--- RECENT OBSERVATIONS ---");
                        if let Ok(mut obs_stmt) = conn.prepare(&format!("SELECT id, source_step, kind, source, substr(content, 1, 150) FROM {} ORDER BY id DESC LIMIT 10", t)) {
                            let rows = obs_stmt.query_map([], |row| {
                                Ok((
                                    row.get::<_, i64>(0)?,
                                    row.get::<_, i64>(1)?,
                                    row.get::<_, String>(2)?,
                                    row.get::<_, String>(3)?,
                                    row.get::<_, String>(4)?,
                                ))
                            });
                            if let Ok(iter) = rows {
                                for r in iter.filter_map(|x| x.ok()) {
                                    println!("  [Obs #{}] Step: {} | Kind: {} | Src: {} | Content: {}", r.0, r.1, r.2, r.3, r.4.replace('\n', " "));
                                }
                            }
                        }
                    }

                    if t == "session_timeline" {
                        println!("\n--- RECENT TIMELINE ---");
                        if let Ok(mut time_stmt) = conn.prepare(&format!("SELECT id, timestamp, event_type, description FROM {} ORDER BY timestamp DESC LIMIT 10", t)) {
                            let rows = time_stmt.query_map([], |row| {
                                Ok((
                                    row.get::<_, String>(0)?,
                                    row.get::<_, String>(1)?,
                                    row.get::<_, String>(2)?,
                                    row.get::<_, String>(3)?,
                                ))
                            });
                            if let Ok(iter) = rows {
                                for r in iter.filter_map(|x| x.ok()) {
                                    println!("  [Event] Type: {} | Time: {} | Desc: {}", r.2, r.1, r.3);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
