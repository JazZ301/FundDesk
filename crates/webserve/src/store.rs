use mysql::prelude::*;
use mysql::Pool;

#[derive(Clone)]
pub struct Store {
    pool: Pool,
}

impl Store {
    pub fn connect(url: &str) -> Result<Self, String> {
        let options = mysql::Opts::from_url(url).map_err(|error| error.to_string())?;
        let pool = Pool::new(options).map_err(|error| error.to_string())?;
        Ok(Self { pool })
    }

    pub fn load_board(&self, hash: &str) -> Result<Option<String>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_first::<String, _, _>(
                "SELECT board_json FROM web_users WHERE token_hash = ? LIMIT 1",
                (hash,),
            )
            .map_err(|error| error.to_string())
    }

    pub fn save(&self, hash: &str, board: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO web_users (token_hash, board_json, board_bytes) VALUES (?, ?, ?) \
                 ON DUPLICATE KEY UPDATE board_json = VALUES(board_json), \
                 board_bytes = VALUES(board_bytes), updated_at = CURRENT_TIMESTAMP(3)",
                (hash, board, board.len()),
            )
            .map_err(|error| error.to_string())
    }

    pub fn hashes(&self) -> Result<Vec<String>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .query::<String, _>("SELECT token_hash FROM web_users")
            .map_err(|error| error.to_string())
    }

    pub fn load_files(&self, hash: &str) -> Result<Vec<(String, String)>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec::<(String, String), _, _>(
                "SELECT name, content FROM web_user_files WHERE token_hash = ?",
                (hash,),
            )
            .map_err(|error| error.to_string())
    }

    pub fn save_file(&self, hash: &str, name: &str, content: &str) -> Result<(), String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        connection
            .exec_drop(
                "INSERT INTO web_user_files (token_hash, name, content) VALUES (?, ?, ?) \
                 ON DUPLICATE KEY UPDATE content = VALUES(content), \
                 updated_at = CURRENT_TIMESTAMP(3)",
                (hash, name, content),
            )
            .map_err(|error| error.to_string())
    }

    /// 回收一个从未写入真实持仓的空会话，避免匿名会话把 500 个名额占满。
    pub fn evict_one_empty(&self, max_bytes: usize) -> Result<Option<String>, String> {
        let mut connection = self.pool.get_conn().map_err(|error| error.to_string())?;
        let hash = connection
            .exec_first::<String, _, _>(
                "SELECT token_hash FROM web_users WHERE board_bytes <= ? \
                 ORDER BY last_seen_at ASC LIMIT 1",
                (max_bytes,),
            )
            .map_err(|error| error.to_string())?;
        if let Some(hash) = &hash {
            connection
                .exec_drop("DELETE FROM web_user_files WHERE token_hash = ?", (hash,))
                .map_err(|error| error.to_string())?;
            connection
                .exec_drop("DELETE FROM web_users WHERE token_hash = ?", (hash,))
                .map_err(|error| error.to_string())?;
        }
        Ok(hash)
    }

    pub fn touch(&self, hash: &str) {
        if let Ok(mut connection) = self.pool.get_conn() {
            let _: Result<(), _> = connection.exec_drop(
                "UPDATE web_users SET last_seen_at = CURRENT_TIMESTAMP(3) WHERE token_hash = ?",
                (hash,),
            );
        }
    }
}
