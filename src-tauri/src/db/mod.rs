use postgresql_embedded::{PostgreSQL, Settings};
use sha2::{Digest, Sha384};
use sqlx::postgres::{PgPool, PgPoolOptions};
use std::path::Path;

const DB_NAME: &str = "deadlock_mm";

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("embedded postgres error: {0}")]
    Embedded(String),
    #[error("database error: {0}")]
    Sql(#[from] sqlx::Error),
    #[error("migration error: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// True when `applied` is the checksum of `sql` with other line endings.
fn differs_only_in_line_endings(sql: &str, applied: &[u8]) -> bool {
    let lf = sql.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    [lf, crlf].iter().any(|text| Sha384::digest(text.as_bytes()).as_slice() == applied)
}

/// sqlx checksums the raw bytes of a migration file, so a build made from a CRLF checkout rejects a database
/// created by an LF build (and the other way round). Accept that one difference before running the migrations;
/// any real change to an applied migration still fails.
async fn migrate(pool: &PgPool) -> Result<(), DbError> {
    let migrator = sqlx::migrate!("./migrations");
    let has_table: bool = sqlx::query_scalar("SELECT to_regclass('_sqlx_migrations') IS NOT NULL").fetch_one(pool).await?;
    if has_table {
        let applied: Vec<(i64, Vec<u8>)> = sqlx::query_as("SELECT version, checksum FROM _sqlx_migrations").fetch_all(pool).await?;
        for (version, checksum) in applied {
            let Some(m) = migrator.iter().find(|m| m.version == version) else { continue };
            if m.checksum.as_ref() != checksum.as_slice() && differs_only_in_line_endings(m.sql.as_str(), &checksum) {
                sqlx::query("UPDATE _sqlx_migrations SET checksum = $1 WHERE version = $2")
                    .bind(m.checksum.to_vec())
                    .bind(version)
                    .execute(pool)
                    .await?;
            }
        }
    }
    migrator.run(pool).await?;
    Ok(())
}

/// Local PostgreSQL started by the app itself (no external server, no admin rights).
/// Binaries are bundled at build time, so first start needs no internet.
pub struct Db {
    pub pool: PgPool,
    pg: PostgreSQL,
}

impl Db {
    pub async fn start(app_dir: &Path) -> Result<Self, DbError> {
        let pg_dir = app_dir.join("postgres");
        std::fs::create_dir_all(&pg_dir)?;

        // Stable password across runs, stored next to the data (local-only listener).
        let pw_file = pg_dir.join("password");
        let password = match std::fs::read_to_string(&pw_file) {
            Ok(p) if !p.trim().is_empty() => p.trim().to_string(),
            _ => {
                let p = hex::encode(rand_bytes());
                std::fs::write(&pw_file, &p)?;
                p
            }
        };

        let mut settings = Settings {
            installation_dir: pg_dir.join("bin"),
            data_dir: pg_dir.join("data"),
            password_file: pg_dir.join("pgpass"),
            host: "127.0.0.1".into(),
            port: 0, // pick a free port on every start
            password,
            temporary: false,
            timeout: Some(std::time::Duration::from_secs(120)), // initdb is slow on Windows with antivirus
            ..Settings::default()
        };
        let other = server_for_data(&pg_dir, &settings.version.to_string())?;
        let bundled = other.is_none();
        if let Some(version) = other {
            settings.version = format!("={version}").parse().map_err(|_| DbError::Embedded(format!("bad server version {version}")))?;
        }

        // A server left behind by a run that was killed (crash, forced quit, update restart) keeps the data
        // folder locked: starting a second one then waits for its full timeout and fails. Use the live one
        // when it answers, else clear it away.
        if let Some((pid, port)) = leftover_server(&pg_dir.join("data")).await {
            let url = format!("postgres://{}:{}@127.0.0.1:{port}/{DB_NAME}", settings.username, settings.password);
            let connect = PgPoolOptions::new().max_connections(5).acquire_timeout(std::time::Duration::from_secs(3)).connect(&url);
            if let Ok(pool) = connect.await {
                migrate(&pool).await?;
                return Ok(Self { pool, pg: PostgreSQL::new(settings) });
            }
            let _ = std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags_hidden().output();
        }

        let mut pg = PostgreSQL::new(settings);
        pg.setup().await.map_err(|e| DbError::Embedded(e.to_string()))?;
        pg.start().await.map_err(|e| DbError::Embedded(e.to_string()))?;
        if !pg.database_exists(DB_NAME).await.map_err(|e| DbError::Embedded(e.to_string()))? {
            pg.create_database(DB_NAME).await.map_err(|e| DbError::Embedded(e.to_string()))?;
        }

        let pool = PgPoolOptions::new().max_connections(5).connect(&pg.settings().url(DB_NAME)).await?;
        migrate(&pool).await?;
        // The database is open with the bundled server, so servers of other versions are of no use any more.
        if bundled {
            let (bin, used) = (pg_dir.join("bin"), pg.settings().installation_dir.clone());
            tokio::task::spawn_blocking(move || remove_other_servers(&bin, &used));
        }
        Ok(Self { pool, pg })
    }

    /// Stop the server without consuming the handle (used on app exit).
    pub async fn shutdown(&self) -> Result<(), DbError> {
        self.pool.close().await;
        self.pg.stop().await.map_err(|e| DbError::Embedded(e.to_string()))
    }

    pub async fn stop(self) -> Result<(), DbError> {
        self.pool.close().await;
        self.pg.stop().await.map_err(|e| DbError::Embedded(e.to_string()))
    }
}

/// A database opens only with a server of the major version that created it. When that is not the bundled one
/// (0.2.4 shipped PostgreSQL 19, so fresh installs of it have a 19 database), this returns the version of the
/// newest matching server already unpacked in `postgres/bin`. `None`: use the bundled server.
fn server_for_data(pg_dir: &Path, bundled: &str) -> Result<Option<String>, DbError> {
    // no PG_VERSION: there is no database yet
    let Ok(data) = std::fs::read_to_string(pg_dir.join("data").join("PG_VERSION")) else { return Ok(None) };
    let data = data.trim();
    if bundled.trim_start_matches('=').split('.').next() == Some(data) {
        return Ok(None);
    }
    std::fs::read_dir(pg_dir.join("bin"))
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            let numbers: Vec<u64> = name.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
            (numbers.len() == 3 && name.split('.').next() == Some(data) && entry.path().join("bin").is_dir()).then_some((numbers, name))
        })
        .max()
        .map(|(_, name)| Some(name))
        .ok_or_else(|| DbError::Embedded(format!("the database was made by PostgreSQL {data}, and the files of that server are missing")))
}

/// Deletes the unpacked servers in `bin` except `used`. Only folders named like a version (`19.0.0`) count, and
/// nothing is deleted unless `used` is one of them.
fn remove_other_servers(bin: &Path, used: &Path) {
    let is_version = |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.split('.').count() == 3 && n.split('.').all(|x| x.parse::<u64>().is_ok()));
    if used.parent() != Some(bin) || !is_version(used) || !used.join("bin").is_dir() {
        return;
    }
    for dir in std::fs::read_dir(bin).into_iter().flatten().flatten().map(|e| e.path()) {
        if dir != used && dir.is_dir() && is_version(&dir) {
            if let Err(e) = std::fs::remove_dir_all(&dir) {
                eprintln!("{} was not removed: {e}", dir.display());
            }
        }
    }
}

/// The port of a server still running on `data`, per its `postmaster.pid`. A pid file whose process is gone
/// is ignored (the server's own start-up clears it); a process that is alive but unusable is stopped.
async fn leftover_server(data: &Path) -> Option<(u32, u16)> {
    let text = std::fs::read_to_string(data.join("postmaster.pid")).ok()?;
    let mut lines = text.lines();
    let pid: u32 = lines.next()?.trim().parse().ok()?;
    let port: u16 = lines.nth(2)?.trim().parse().ok()?;
    // asked of the system itself: `tasklist` goes through WMI and can hang for minutes, holding every file action back.
    // The name is checked too: the number may by now belong to some other program, which must not be stopped.
    let alive = tokio::task::spawn_blocking(move || is_postgres(pid)).await.unwrap_or(false);
    alive.then_some((pid, port))
}

fn is_postgres(pid: u32) -> bool {
    let pid = sysinfo::Pid::from_u32(pid);
    let mut system = sysinfo::System::new();
    system.refresh_processes_specifics(sysinfo::ProcessesToUpdate::Some(&[pid]), true, sysinfo::ProcessRefreshKind::nothing());
    system.process(pid).is_some_and(|p| p.name().to_string_lossy().to_ascii_lowercase().starts_with("postgres"))
}

trait HiddenWindow {
    fn creation_flags_hidden(&mut self) -> &mut Self;
}
impl HiddenWindow for std::process::Command {
    #[cfg(windows)]
    fn creation_flags_hidden(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }
    #[cfg(not(windows))]
    fn creation_flags_hidden(&mut self) -> &mut Self {
        self
    }
}

fn rand_bytes() -> [u8; 16] {
    // Not cryptographic secrecy against local users; the server only listens on 127.0.0.1.
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let mut out = [0u8; 16];
    out.copy_from_slice(&(n ^ (std::process::id() as u128) << 64).to_le_bytes());
    out
}

#[cfg(test)]
mod leftover_tests {
    #[test]
    fn a_number_that_is_not_a_database_server_is_left_alone() {
        assert!(!super::is_postgres(std::process::id()));
        assert!(!super::is_postgres(u32::MAX - 1));
    }
}

#[cfg(test)]
mod server_version_tests {
    use super::*;

    fn pg_dir(data: Option<&str>, servers: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        if let Some(v) = data {
            std::fs::create_dir_all(dir.path().join("data")).unwrap();
            std::fs::write(dir.path().join("data").join("PG_VERSION"), format!("{v}\n")).unwrap();
        }
        for s in servers {
            std::fs::create_dir_all(dir.path().join("bin").join(s).join("bin")).unwrap();
        }
        dir
    }

    #[test]
    fn bundled_server_for_a_new_or_matching_database() {
        assert_eq!(server_for_data(pg_dir(None, &["19.0.0"]).path(), "=18.7.0").unwrap(), None);
        assert_eq!(server_for_data(pg_dir(Some("18"), &["18.7.0", "19.0.0"]).path(), "=18.7.0").unwrap(), None);
    }

    #[test]
    fn newest_unpacked_server_of_the_database_major() {
        let dir = pg_dir(Some("19"), &["18.7.0", "19.0.0", "19.2.0", "19.10.0"]);
        assert_eq!(server_for_data(dir.path(), "=18.7.0").unwrap().as_deref(), Some("19.10.0"));
    }

    #[test]
    fn only_the_server_in_use_is_kept() {
        let dir = pg_dir(Some("18"), &["18.7.0", "18.6.1", "19.0.0", "notes"]);
        let bin = dir.path().join("bin");
        let left = || {
            let mut v: Vec<_> = std::fs::read_dir(&bin).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        };
        remove_other_servers(&bin, &bin.join("18.9.9"));
        remove_other_servers(&bin, dir.path());
        assert_eq!(left().len(), 4, "the server in use is not there: nothing is deleted");
        remove_other_servers(&bin, &bin.join("18.7.0"));
        assert_eq!(left(), ["18.7.0", "notes"]);
    }

    #[test]
    fn says_which_server_is_missing() {
        let error = server_for_data(pg_dir(Some("19"), &["18.7.0"]).path(), "=18.7.0").unwrap_err();
        assert!(error.to_string().contains("PostgreSQL 19"));
    }

    /// Starts real servers. `KAE_PG_TEST_DIR` is an app folder prepared by hand: empty for a new database,
    /// or holding a database of another version. Prints the version of the server that opened it.
    #[tokio::test]
    #[ignore]
    async fn opens_the_database_in_test_dir() {
        let dir = std::path::PathBuf::from(std::env::var("KAE_PG_TEST_DIR").unwrap());
        let db = Db::start(&dir).await.unwrap();
        let version: String = sqlx::query_scalar("SHOW server_version").fetch_one(&db.pool).await.unwrap();
        println!("{}: server {version}", dir.display());
        db.stop().await.unwrap();
    }
}

#[cfg(test)]
mod line_ending_tests {
    use super::*;

    #[test]
    fn accepts_only_a_line_ending_difference() {
        let lf = "CREATE TABLE a (\n    id INT\n);\n";
        let crlf_sum = Sha384::digest(lf.replace('\n', "\r\n").as_bytes());
        assert!(differs_only_in_line_endings(lf, crlf_sum.as_slice()));
        assert!(!differs_only_in_line_endings("CREATE TABLE b ();\n", crlf_sum.as_slice()));
    }
}
