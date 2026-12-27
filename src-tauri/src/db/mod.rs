mod connection;
mod error;
mod migrations;

pub(crate) use connection::open_connection;
pub use connection::{
    export_database, schema_version, snapshot_database_file, validate_database, Db, DB_KEY_LEN,
};
pub use error::{DbError, DbResult, RiskInfo};
pub use migrations::{checksum, Migration, CORE_MIGRATIONS};

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
