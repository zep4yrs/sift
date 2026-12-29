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
          CREATE TABLE IF NOT EXISTS held(object TEXT PRIMARY KEY, reason TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS managed(path TEXT PRIMARY KEY, object TEXT NOT NULL, created TEXT NOT NULL, batch TEXT NOT NULL);")?;
        let integrity: String = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        ensure!(integrity == "ok", "操作日志校验失败，暂停文件变更");
        Ok(Self { conn })
    }
    pub fn get<T: DeserializeOwned>(&self, k: &str) -> Result<Option<T>> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT data FROM kv WHERE k=?", [k], |r| r.get(0))
            .optional()?;
        v.map(|s| serde_json::from_str::<T>(&s).with_context(|| format!("本机配置 {k} 无法解析")))
            .transpose()
    }
    pub fn set<T: Serialize>(&self, k: &str, v: &T) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO kv VALUES (?,?)",
            params![k, serde_json::to_string(v)?],
        )?;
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
    ) -> Result<()> {
        let t = self.conn.transaction()?;
        t.execute("DELETE FROM kv WHERE k = 'draft'", [])?;
        for (name, data) in [
            ("baseline", serde_json::to_string(baseline)?),
            ("inbox", serde_json::to_string(inbox)?),
            ("paused", serde_json::to_string(&paused)?),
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
        Ok(())
    }
    pub fn hold(&self, object: &str, reason: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO held VALUES (?,?)",
            params![object, reason],
        )?;
        Ok(())
    }
    pub fn unhold(&self, object: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM held WHERE object=?", [object])?;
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
    pub fn record(&self, id: &str) -> Result<Record> {
        let data: String = self
            .conn
            .query_row("SELECT data FROM journal WHERE id=?", [id], |r| r.get(0))
            .context("该操作记录不存在")?;
        Ok(serde_json::from_str(&data)?)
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
    pub fn recover(&self) -> Result<Vec<String>> {
        let mut warnings = vec![];
        for mut r in self.records(true)? {
            let restored = r.entry.status == "restoring";
            let src = &r.entry.source;
            let dest = &r.entry.destination;
            let bound = r.parents.iter().all(|b| guard::check_binding(b).is_ok());
            let valid = |p: &Path| guard::stamp(p).is_ok_and(|s| s == r.stamp);
            let (status, why) = if bound && valid(dest) && guard::absent(src).is_ok() {
                ("moved", "已核对目标与原始文件身份")
            } else if bound && valid(src) && guard::absent(dest).is_ok() {
                (
                    if restored { "undone" } else { "cancelled" },
                    "原位文件已核实",
                )
            } else {
                warnings.push(format!("「{}」两端状态不明确，已保留现场", label(src)));
                (
                    "conflict",
                    "中断后无法核实归档结果，请在资源管理器中检查两端",
                )
            };
            if status == "undone" {
                r.entry.reverted = Some(now())
            }
            if status != "cancelled" {
                self.hold(&r.stamp.object, "恢复核验")?;
            }
            r.entry.status = status.into();
            r.entry.note = why.into();
            self.save(&r)?;
        }
        Ok(warnings)
    }
}
