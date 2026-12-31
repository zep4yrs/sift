use crate::{guard, model::*};
use anyhow::{ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

pub struct Store {
    conn: Connection,
    #[cfg(test)]
    pub(crate) kv_log: std::cell::RefCell<Vec<(String, usize)>>,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA trusted_schema=OFF;
          CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY, data TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS journal(id TEXT PRIMARY KEY, batch TEXT NOT NULL, changed INTEGER NOT NULL, status TEXT NOT NULL, data TEXT NOT NULL);
          CREATE INDEX IF NOT EXISTS journal_history ON journal(changed DESC);
          CREATE INDEX IF NOT EXISTS journal_status ON journal(status);
          CREATE TABLE IF NOT EXISTS archive_index(op TEXT PRIMARY KEY, heading TEXT NOT NULL, tone TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS headings(path TEXT PRIMARY KEY, data TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS held(object TEXT PRIMARY KEY, reason TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS managed(path TEXT PRIMARY KEY, object TEXT NOT NULL, created TEXT NOT NULL, batch TEXT NOT NULL);")?;
        let integrity: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        ensure!(integrity == "ok", "操作日志校验失败，暂停文件变更");
        Ok(Self {
            conn,
            #[cfg(test)]
            kv_log: std::cell::RefCell::new(Vec::new()),
        })
    }
    pub fn get<T: DeserializeOwned>(&self, k: &str) -> Result<Option<T>> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT data FROM kv WHERE k=?", [k], |r| r.get(0))
            .optional()?;
        v.map(|s| serde_json::from_str::<T>(&s).with_context(|| format!("本机配置 {k} 无法解析")))
            .transpose()
    }
    #[cfg(test)]
    fn log_kv(&self, k: &str, len: usize) {
        self.kv_log.borrow_mut().push((k.to_string(), len));
    }
    #[cfg(test)]
    pub(crate) fn kv_writes(&self, key: &str) -> (usize, usize) {
        self.kv_log
            .borrow()
            .iter()
            .filter(|(k, _)| k == key)
            .fold((0, 0), |(n, bytes), (_, len)| (n + 1, bytes + len))
    }
    pub fn set<T: Serialize>(&self, k: &str, v: &T) -> Result<()> {
        let data = serde_json::to_string(v)?;
        #[cfg(test)]
        self.log_kv(k, data.len());
        self.conn
            .execute("INSERT OR REPLACE INTO kv VALUES (?,?)", params![k, data])?;
        Ok(())
    }
    pub fn clear(&self, k: &str) -> Result<()> {
        self.conn.execute("DELETE FROM kv WHERE k=?", [k])?;
        Ok(())
    }
    pub fn install(
        &mut self,
        a: &Active,
        baseline: &HashMap<String, String>,
        inbox: &[(PathBuf, String)],
        paused: bool,
        legacy: &HashMap<String, String>,
    ) -> Result<()> {
        let t = self.conn.transaction()?;
        t.execute("DELETE FROM kv WHERE k = 'draft'", [])?;
        // A newly authorized configuration starts with a clean title index.
        // This also forgets data in locations removed from the source list.
        t.execute("DELETE FROM headings", [])?;
        t.execute("DELETE FROM archive_index", [])?;
        let legacy_data = serde_json::to_string(legacy)?;
        #[cfg(test)]
        let legacy_len = legacy_data.len();
        for (name, data) in [
            ("baseline", serde_json::to_string(baseline)?),
            ("inbox", serde_json::to_string(inbox)?),
            ("paused", serde_json::to_string(&paused)?),
            ("legacy", legacy_data),
        ] {
            t.execute(
                "INSERT OR REPLACE INTO kv VALUES (?,?)",
                params![name, data],
            )?;
        }
        t.execute(
            "INSERT OR REPLACE INTO kv VALUES ('active',?)",
            [serde_json::to_string(a)?],
        )?;
        t.commit()?;
        #[cfg(test)]
        self.log_kv("legacy", legacy_len);
        Ok(())
    }
    pub fn index_archive(&self, id: &str, i: &Insight) -> Result<()> {
        let heading = if !i.conflict && !i.uncertain && crate::recognition::indexable(&i.title) {
            &i.title
        } else {
            ""
        };
        if !heading.is_empty() || !i.tone.is_empty() {
            self.conn.execute(
                "INSERT OR REPLACE INTO archive_index(op,heading,tone) VALUES (?,?,?)",
                params![id, heading, i.tone],
            )?;
        }
        Ok(())
    }
    pub fn entries(&self, include_index: bool) -> Result<Vec<Entry>> {
        // Avoid decoding stamp chains, digests and undo data on each UI refresh.
        let mut q=self.conn.prepare("SELECT json_extract(j.data,'$.entry'),i.heading,i.tone FROM journal j LEFT JOIN archive_index i ON i.op=j.id AND ?1 WHERE j.status!='cancelled' ORDER BY j.changed DESC,j.rowid DESC")?;
        let mut rows = q.query([include_index])?;
        let mut entries = Vec::new();
        while let Some(row) = rows.next()? {
            let mut e: Entry = serde_json::from_str(row.get_ref(0)?.as_str()?)?;
            if matches!(e.status.as_str(), "prepared" | "restoring") {
                e.status = "conflict".into();
                e.note = "操作日志尚未写完。请检查磁盘剩余空间、保留两个位置的原件，然后重新核对。"
                    .into();
            }
            e.heading = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            e.tone = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            entries.push(e);
        }
        Ok(entries)
    }
    pub fn headings(&self) -> Result<HashMap<String, (Stamp, Insight)>> {
        let mut q = self
            .conn
            .prepare("SELECT path,data FROM headings LIMIT 16384")?;
        let rows = q.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            // Old/incomplete entries can always be regenerated from authorized originals.
            if let Ok(pair) = serde_json::from_str::<(Stamp, Insight)>(&v) {
                out.insert(k, pair);
            }
        }
        Ok(out)
    }
    pub fn cache_heading(&self, k: &str, st: &Stamp, i: &Insight) -> Result<()> {
        if i.title.is_empty()
            || i.conflict
            || i.uncertain
            || i.title.chars().count() > 72
            || !crate::recognition::indexable(&i.title)
        {
            return Ok(());
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO headings(path,data) VALUES (?,?)",
            params![k, serde_json::to_string(&(st, i))?],
        )?;
        Ok(())
    }
    pub fn forget_heading(&self, k: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM headings WHERE path=?", [k])?;
        Ok(())
    }
    pub fn clear_headings(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM headings; DELETE FROM archive_index;")?;
        Ok(())
    }
    pub fn hold(&self, object: &str, reason: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO held VALUES (?,?)",
            params![object, reason],
        )?;
        Ok(())
    }
    pub fn set_holds(&mut self, files: &[(String, String)], hold: bool) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (object, k) in files {
            if hold {
                tx.execute(
                    "INSERT OR REPLACE INTO held VALUES (?,'用户选择保留')",
                    [object],
                )?;
                tx.execute("DELETE FROM headings WHERE path=?", [k])?;
            } else {
                tx.execute("DELETE FROM held WHERE object=?", [object])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn holds(&self) -> Result<HashSet<String>> {
        let mut q = self.conn.prepare("SELECT object FROM held")?;
        let rows = q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        Ok(rows)
    }
    pub fn managed(&self, path: &Path) -> Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT object FROM managed WHERE path=?",
                [key(path)],
                |r| r.get(0),
            )
            .optional()
            .map_err(Into::into)
    }
    pub fn created(&self, bind: &Binding, batch: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO managed(path,object,created,batch) VALUES (?,?,?,?)",
            params![
                key(&bind.path),
                bind.object,
                bind.path.to_str().context("目录编码异常")?,
                batch
            ],
        )?;
        Ok(())
    }
    pub fn managed_in(&self, batch: &str) -> Result<Vec<Binding>> {
        let mut q = self.conn.prepare(
            "SELECT object,created FROM managed WHERE batch=? ORDER BY length(path) DESC",
        )?;
        let rows = q
            .query_map([batch], |r| {
                Ok(Binding {
                    object: r.get(0)?,
                    path: PathBuf::from(r.get::<_, String>(1)?),
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }
    pub fn forget_folder(&self, d: &Binding) -> Result<()> {
        self.conn.execute(
            "DELETE FROM managed WHERE path=? AND object=?",
            params![key(&d.path), d.object],
        )?;
        Ok(())
    }
    pub fn save(&self, r: &Record) -> Result<()> {
        let e = &r.entry;
        self.conn.execute("INSERT INTO journal(id,batch,changed,status,data) VALUES(?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET status=excluded.status,data=excluded.data",
            params![e.id,e.batch,e.time,e.status,serde_json::to_string(&r)?])?;
        Ok(())
    }
    /// Commit the result, protection and optional search data together. The
    /// pre-rename journal record was durably committed *before* this transaction.
    pub fn finish(&self, record: &Record, insight: Option<&Insight>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if record.entry.status != "cancelled" {
            self.hold(&record.stamp.object, "原件已核对，不再自动处理")?;
        }
        self.save(record)?;
        if let Some(i) = insight {
            self.index_archive(&record.entry.id, i)?;
        }
        tx.commit()?;
        Ok(())
    }
    /// Store the latest undo failure on an entry that is still archived.
    /// The status and recorded locations stay untouched; if a concurrent
    /// transition already moved the entry out of `moved`, this is a no-op.
    pub fn mark_undo_failure(
        &self,
        id: &str,
        reason: &str,
        cause: Option<UndoCause>,
        at: i64,
    ) -> Result<bool> {
        let mut r = self.record(id)?;
        if r.entry.status != "moved" {
            return Ok(false);
        }
        r.entry.undo_error = reason.to_owned();
        r.entry.undo_cause = cause;
        r.entry.undo_failed_at = Some(at);
        self.save(&r)?;
        Ok(true)
    }
    pub fn has_pending(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM journal WHERE status IN ('prepared','restoring'))",
            [],
            |row| row.get(0),
        )?)
    }
    pub fn record(&self, id: &str) -> Result<Record> {
        let data: String = self
            .conn
            .query_row("SELECT data FROM journal WHERE id=?", [id], |r| r.get(0))
            .context("该操作记录不存在")?;
        Ok(serde_json::from_str(&data)?)
    }
    pub fn last_journal_row(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COALESCE(MAX(rowid),0) FROM journal", [], |row| {
                row.get(0)
            })?)
    }
    pub fn project_records(&self) -> Result<Vec<(i64, Record)>> {
        // Ignore the old format, which had no project key. Never rescan source files.
        let mut q = self.conn.prepare("SELECT rowid,data FROM journal WHERE status='moved'
          AND length(json_extract(data,'$.entry.project'))>0 AND json_extract(data,'$.entry.automatic')=0
          ORDER BY rowid DESC")?;
        let mut results = Vec::new();
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            results.push((
                row.get(0)?,
                serde_json::from_str(row.get_ref(1)?.as_str()?)?,
            ));
        }
        Ok(results)
    }
    pub fn records(&self, pending: bool) -> Result<Vec<Record>> {
        let sql = if pending {
            "SELECT data FROM journal WHERE status IN ('prepared','restoring') ORDER BY changed"
        } else {
            "SELECT data FROM journal WHERE status NOT IN ('cancelled') ORDER BY changed DESC,rowid DESC"
        };
        let mut q = self.conn.prepare(sql)?;
        let mut out = Vec::new();
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        for row in rows {
            out.push(serde_json::from_str(&row?)?)
        }
        Ok(out)
    }
    pub fn has_conflicts(&self) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM journal WHERE status IN ('conflict','prepared','restoring'))",
            [],
            |row| row.get(0),
        )?)
    }
    pub fn recheck(&self, id: &str) -> Result<Entry> {
        let record = self.record(id)?;
        ensure!(
            matches!(
                record.entry.status.as_str(),
                "conflict" | "prepared" | "restoring"
            ),
            "只有中断后需复核的记录可以重新核对"
        );
        self.reconcile(record)
    }
    // Compare identities under pinned parent directories. Recovery writes only the local journal.
    fn reconcile(&self, mut r: Record) -> Result<Entry> {
        let src = &r.entry.source;
        let dest = &r.entry.destination;
        let directories = guard::HeldDirs::lock(&r.parents).ok();
        let valid = |p: &Path| guard::stamp(p).is_ok_and(|s| s == r.stamp);
        let (status, note) = if directories.is_some() && valid(dest) && guard::absent(src).is_ok() {
            ("moved", "已核对目标文件身份，原位置为空")
        } else if directories.is_some() && valid(src) && guard::absent(dest).is_ok() {
            (
                if r.entry.status == "prepared" {
                    "cancelled"
                } else {
                    "undone"
                },
                "已核实原文件在原位，归档位置为空",
            )
        } else {
            ("conflict","无法确认原文件的唯一位置。请先核对两个路径，保留两端文件。重新核对只更新记录，不移动或覆盖文件。")
        };
        if status == "undone" {
            r.entry.reverted = Some(now())
        }
        r.entry.status = status.into();
        r.entry.note = note.into();
        r.entry.clear_undo_failure();
        self.finish(&r, None)?;
        Ok(r.entry)
    }
    pub fn recover(&self) -> Result<Vec<String>> {
        let mut warnings = vec![];
        for r in self.records(true)? {
            let e = self.reconcile(r)?;
            if e.status == "conflict" {
                warnings.push(format!(
                    "「{}」两端状态不明确，已保留现场",
                    label(&e.source)
                ));
            }
        }
        Ok(warnings)
    }
}
