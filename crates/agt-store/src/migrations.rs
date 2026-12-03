use rusqlite::Connection;

const MIGRATIONS: &[&str] = &[include_str!("migrations/0001_init.sql")];

fn versioned() -> impl Iterator<Item = (u32, &'static str)> {
    (1u32..).zip(MIGRATIONS.iter().copied())
}

pub(crate) fn schema_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
}

pub(crate) fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let current = schema_version(conn)?;
    for (version, sql) in versioned().filter(|(version, _)| *version > current) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

pub(crate) fn latest_version() -> u32 {
    versioned().last().map_or(0, |(version, _)| version)
}
